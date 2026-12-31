//! Check discovery, movement budgets and action order across resets.
use super::*;

fn unit(tile: u32, side: u32, flags: u32) -> Unit {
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

/// Every stop of the last search, and the moves left there.
fn stops(sim: &Sim<'_>) -> Vec<(u32, u32)> {
    let reach = &sim.searches[sim.search].reach;
    (reach.iter())
        .map(|t| (*t, sim.reachable_with(*t).unwrap()))
        .collect()
}

/// Update the ordered answer at every improvement. Always inspect the
/// outgoing edges, even when the remaining budget is zero.
fn walk(sim: &Sim<'_>) -> Vec<(u32, u32)> {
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

#[test]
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
            assert_eq!(stops(&sim), walk(&sim));
        }
    }
}

#[test]
fn an_arrival_with_zero_movement_can_still_cross_a_free_edge() {
    let units = vec![unit(0, OURS, F_MELEE)];
    let mut board = plain_board(3, 1, &units, 10);
    board.edge[0] = 3 * MP;
    board.edge[6] = 0;
    let state = State::new(&board, units, vec![]);
    let mut sim = Sim::new(&board, &state, Weights::default(), None);
    sim.flood(0);
    assert_eq!(stops(&sim), [(0, 3 * MP), (1, 0), (2, 0)]);
    sim.reset(&state, 2);
    sim.flood(0);
    assert_eq!(sim.kept[0].next, 1);
    assert_eq!(sim.reachable_with(2), Some(0));
}

#[test]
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
    reference.kept.clear();
    // Change one part of the key at a time, then revisit the opening.
    // Vary the budget enough to evict earlier entries in this bucket.
    for case in 0..24 {
        for pass in 0..2 {
            let slot = sim.kept[22].next;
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
                    n => s.s.units[0].mp = n as u32 * MP / 4,
                }
                s.flood(0);
            }
            if case == 7 || pass == 1 || case == 6 {
                assert_eq!(sim.kept[22].next, slot);
            } else {
                assert_ne!(sim.kept[22].next, slot);
            }
            assert_eq!(stops(&sim), stops(&reference));
            for tile in 0..board.tiles as u32 {
                assert_eq!(sim.reachable_with(tile), reference.reachable_with(tile));
            }
        }
    }
    assert_eq!(sim.kept[22].places.len(), 8);
}

/// A search is kept for the ground it looked at. What stands farther off than
/// the budget carries is no part of it, and what stands nearer is.
#[test]
fn a_kept_search_answers_for_the_ground_within_the_budget_only() {
    let units = vec![
        unit(0, OURS, F_MELEE),
        unit(48, THEIRS, F_ZOC),
        unit(41, OURS, F_RANGED),
    ];
    let board = plain_board(7, 7, &units, 10);
    let initial = State::new(&board, units, vec![]);
    let mut sim = Sim::new(&board, &initial, Weights::default(), None);
    let mut plain = Sim::new(&board, &initial, Weights::default(), None);
    plain.kept.clear();
    let (mut far, mut near) = (0, 0);
    for to in 1..48 {
        if to == 41 {
            continue;
        }
        for s in [&mut sim, &mut plain] {
            s.reset(&initial, u64::from(to));
            s.flood(0);
            s.relocate(1, to);
        }
        let slot = sim.kept[0].next;
        sim.flood(0);
        plain.flood(0);
        assert_eq!(stops(&sim), stops(&plain), "enemy on {to}");
        for t in 0..board.tiles as u32 {
            assert_eq!(sim.reachable_with(t), plain.reachable_with(t));
        }
        // Three moves over open ground, and a zone of control one tile wide.
        if board.d(0, to) > 4 {
            assert_eq!(sim.kept[0].next, slot, "enemy on {to}");
            far += 1;
        } else {
            assert_ne!(sim.kept[0].next, slot, "enemy on {to}");
            near += 1;
        }
    }
    assert!(far > 10 && near > 10, "{far} far, {near} near");
}

/// The searches are numbered to tell new marks from old ones. When the
/// numbers run out, nothing marked before may count.
#[test]
fn no_mark_outlives_the_numbers_of_the_searches() {
    let units = vec![unit(24, OURS, F_MELEE), unit(26, THEIRS, F_ZOC)];
    let board = plain_board(7, 7, &units, 10);
    let state = State::new(&board, units, vec![]);
    let mut sim = Sim::new(&board, &state, Weights::default(), None);
    // The marks of an open board, under the numbers that come up again.
    sim.s.units[1].hp = 0;
    sim.s.occ[26] = NO_UNIT;
    for mp in 1..=3 {
        sim.s.units[0].mp = mp * MP;
        sim.flood(0);
    }
    sim.stamp = u32::MAX - 1;
    for (case, mp) in [3, 2, 1, 3, 2, 1].into_iter().enumerate() {
        sim.reset(&state, case as u64);
        sim.s.units[0].mp = mp * MP;
        sim.flood(0);
        assert_eq!(stops(&sim), walk(&sim), "search {case}");
        for t in 0..board.tiles as u32 {
            assert_eq!(
                sim.reachable_with(t).is_some(),
                stops(&sim).iter().any(|(stop, _)| *stop == t),
                "search {case}, tile {t}"
            );
        }
    }
}

/// Where a soldier goes that has nothing to strike: the best of all the
/// tiles in reach, and the first found of those as good.
#[test]
fn a_move_goes_to_the_best_tile_of_all_in_reach() {
    let mut seed = 7u32;
    let mut roll = |n: u32| {
        seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
        (seed >> 16) % n
    };
    let (mut retreats, mut advances) = (0, 0);
    for case in 0..400 {
        let mut taken = Vec::new();
        let mut units = Vec::new();
        for i in 0..6 {
            let mut tile = roll(49);
            while taken.contains(&tile) {
                tile = roll(49);
            }
            taken.push(tile);
            let side = if i < 3 { OURS } else { THEIRS };
            let mut u = unit(tile, side, [F_MELEE, F_RANGED][roll(2) as usize]);
            u.hp = if roll(2) == 0 { 20 } else { 100 };
            u.range = 1 + roll(3);
            // Nobody strikes, so everybody moves.
            u.attacks = 0;
            units.push(u);
        }
        let mut board = plain_board(7, 7, &units, 0);
        for t in 0..board.tiles {
            board.defense[t] = [0.0, 3.0, 6.0, -2.0][roll(4) as usize];
            board.heal[t] = [[0, 5, 10, 20][roll(4) as usize], 5];
        }
        board.supplied[1] = false;
        let state = State::new(&board, units, vec![]);
        let mut sim = Sim::new(&board, &state, Weights::default(), None);
        sim.side_turn(OURS);
        // The same turn, each tile scored in full.
        let mut plain = Sim::new(&board, &state, Weights::default(), None);
        for i in sim.order.clone() {
            let i = i as usize;
            let me = plain.s.units[i];
            plain.flood(i);
            let foes = (3..6).map(|j| plain.s.units[j].tile);
            // The nearest, and the first of those as near.
            let goal = foes.clone().min_by_key(|t| board.d(me.tile, *t)).unwrap();
            let mut best = (me.tile, f32::MIN);
            for &t in &plain.searches[plain.search].reach {
                let cover = board.defense[t as usize];
                let score = if me.hp <= plain.w.our_retreat_hp {
                    let gap = foes.clone().map(|f| board.d(t, f)).min().unwrap();
                    let heal = board.healing(i, t as usize, OURS as usize);
                    gap as f32 * 3.0 + (heal as f32 * 0.1 + cover * 0.1)
                } else {
                    let wanted = if me.shoots() { me.range as f32 } else { 1.0 };
                    -(board.d(goal, t) as f32 - wanted).abs() + cover * 0.05
                };
                if score > best.1 {
                    best = (t, score);
                }
            }
            if me.hp <= plain.w.our_retreat_hp {
                retreats += 1;
            } else {
                advances += 1;
            }
            if best.0 != me.tile {
                plain.relocate(i, best.0);
            }
            assert_eq!(sim.s.units[i].tile, best.0, "case {case}, soldier {i}");
        }
    }
    assert!(retreats > 300 && advances > 300);
}

/// The nearest tiles first, and the lower number first of those as near.
#[test]
fn tiles_are_listed_by_distance_and_then_by_number() {
    let units = vec![unit(0, OURS, F_MELEE)];
    let board = plain_board(7, 7, &units, 0);
    let state = State::new(&board, units, vec![]);
    let sim = Sim::new(&board, &state, Weights::default(), None);
    for from in 0..board.tiles as u32 {
        let mut plain: Vec<u32> = (0..board.tiles as u32).collect();
        plain.sort_by_key(|t| board.d(from, *t));
        assert_eq!(sim.near(from), plain);
    }
}

#[test]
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

#[test]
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
fn plain_board(w: i32, h: i32, units: &[Unit], heal: u32) -> Board {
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
                    nbrs[idx(x, y)][d] = idx(nx, ny) as u32;
                }
            }
        }
    }
    let mut dist = vec![0u32; tiles * tiles];
    for a in 0..tiles {
        for b in 0..tiles {
            let (p, q) = (cube(a), cube(b));
            dist[a * tiles + b] =
                (((p.0 - q.0).abs() + (p.1 - q.1).abs() + (p.2 - q.2).abs()) / 2) as u32;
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
        city_at: vec![NO_CITY; tiles],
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

#[test]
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

#[test]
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

#[test]
fn a_blow_passed_over_unrounded_is_never_better_rounded() {
    let mut state = 7u64;
    let mut draw = |n: u32| {
        state = state.wrapping_mul(0x5851_F42D_4C95_7F2D).wrapping_add(1);
        (state >> 33) as u32 % n
    };
    let board = plain_board(4, 4, &[unit(5, OURS, F_MELEE)], 10);
    let (mut passed, mut kept) = (0, 0);
    for _ in 0..20_000 {
        let mut me = unit(5, OURS, F_MELEE);
        me.hp = 1 + draw(100) as i32;
        me.value = draw(4000) as f32 / 7.0;
        let sim = Sim::new(
            &board,
            &State::new(&board, vec![me], vec![]),
            Weights::default(),
            None,
        );
        let hp = 1 + draw(100) as i32;
        let target = draw(4000) as f32 / 7.0;
        let blow = (draw(2000) as f32 / 19.0, draw(2000) as f32 / 19.0);
        let value = sim.blow_value(0, blow.0, blow.1, hp, target);
        // Just beside its own value, at it, and at another blow's.
        for best in [
            value,
            f32::from_bits(value.to_bits() ^ 1),
            value + 0.01,
            -12.0,
            draw(4000) as f32 / 9.0,
        ] {
            if sim.falls_short(0, blow, hp, target, best) {
                assert!(value <= best, "{value} {best} {blow:?}");
                passed += 1;
            } else {
                assert!(value > best - 0.01, "{value} {best} {blow:?}");
                kept += 1;
            }
        }
    }
    assert!(passed > 20_000 && kept > 20_000, "{passed} {kept}");
}
