//! Experiment only: how many turns the road of fewest tiles wastes.
use super::*;
use std::cmp::Reverse;
use std::collections::BinaryHeap;

/// Turns of the fastest road, paying for steps as `route_preview` does.
fn fastest(g: &Game, uid: u32, to: Pos) -> Option<u32> {
    let unit = &g.units[&uid];
    let access = g.unit_territory_access(unit);
    let full = g.unit_max_moves(uid);
    let scale = |left: f64| ((full - left) * 1000.0).round() as i64;
    let mut best: HashMap<Pos, (u32, i64)> = HashMap::from([(unit.pos, (0, scale(unit.moves_left)))]);
    let mut heap = BinaryHeap::from([Reverse((0u32, scale(unit.moves_left), unit.pos))]);
    while let Some(Reverse((turn, used, at))) = heap.pop() {
        if at == to {
            return Some(turn);
        }
        if best[&at] < (turn, used) {
            continue;
        }
        for next in g.nbrs(at) {
            if !g.can_path_through_neighbor(uid, next, &access)
                || g.cliff_ends_road(uid, g.map.get(at)?, g.map.get(next)?)
            {
                continue;
            }
            let cost = g.step_cost_for(uid, at, next);
            let (mut turn, mut left) = (turn, full - used as f64 / 1000.0);
            if left <= 0.0 || (left < cost && left < full) {
                turn += 1;
                left = full;
            }
            let key = (turn, scale((left - cost).max(0.0)));
            if best.get(&next).is_none_or(|old| key < *old) {
                best.insert(next, key);
                heap.push(Reverse((key.0, key.1, next)));
            }
        }
    }
    None
}

/// Turns the AI's own march takes, one `step_toward_range` after another, over 60: none.
fn marched(g: &mut Game, uid: u32, to: Pos) -> Option<u32> {
    let ai = crate::ai::BasicAi::new();
    for day in 1..=60 {
        while g.units[&uid].moves_left > 0.0 && ai.step_toward_range(g, 0, uid, to, 0) {}
        if g.units[&uid].pos == to {
            return Some(day);
        }
        g.turn += 1;
        g.units.get_mut(&uid).unwrap().moves_left = g.unit_max_moves(uid);
    }
    None
}

#[test]
#[ignore]
fn how_many_turns_the_road_of_fewest_tiles_wastes() {
    let quick = std::env::var("QUICK").is_ok();
    if quick {
        let _ = quick_roads::QUICK_ROADS.set(2);
        if let Ok(per) = std::env::var("PER_TILE") {
            quick_roads::PER_TILE.store(per.parse().unwrap(), Ordering::Relaxed);
        }
    }
    let mut rng = crate::rng::Rng::new(77);
    let mut sums: BTreeMap<(&str, bool), [u32; 6]> = BTreeMap::new();
    let (mut asked, mut spent) = (0u32, std::time::Duration::ZERO);
    for seed in 0..8u64 {
        let mut options = GameOptions::new(6, 74, 46, 1_226_900 + seed, 250, 9);
        options.map_script = if seed % 2 == 0 { MapScript::Pangaea } else { MapScript::Continents };
        let mut g = Game::new_with(options);
        for id in g.units.keys().copied().collect::<Vec<_>>() {
            g.remove_unit(id);
        }
        let land: Vec<Pos> = g
            .map
            .tiles
            .values()
            .as_slice()
            .iter()
            .filter(|t| !g.rules.is_water(t) && g.rules.is_passable(t))
            .map(|t| t.pos)
            .collect();
        if std::env::var("RAILS").is_ok() {
            for tier in [1u8, 3, 4, 5] {
                for _ in 0..12 {
                    let mut at = land[rng.randint(0, land.len() as i32 - 1) as usize];
                    let end = land[rng.randint(0, land.len() as i32 - 1) as usize];
                    for _ in 0..12 {
                        if let Some(tile) = g.map.tiles.get_mut(&at) {
                            tile.road = tile.road.max(tier);
                        }
                        let Some(next) = g.nbrs(at).into_iter().filter(|p| land.contains(p)).min_by_key(|p| (g.wdist(*p, end), *p)) else { break };
                        at = next;
                    }
                }
            }
        }
        g.players[0].explored.extend(g.map.tiles.keys().copied().collect::<Vec<_>>());
        for sails in [false, true] {
            if sails {
                g.players[0].techs.insert(crate::name!("shipbuilding"));
            }
            for kind in ["settler", "scout", "horseman", "maryannu_chariot_archer"] {
                for _ in 0..60 {
                    let a = land[rng.randint(0, land.len() as i32 - 1) as usize];
                    let near: Vec<Pos> = g.wdisk(a, 15).into_iter().filter(|p| g.wdist(a, *p) >= 4 && land.contains(p)).collect();
                    if near.is_empty() {
                        continue;
                    }
                    let b = near[rng.randint(0, near.len() as i32 - 1) as usize];
                    let uid = g.spawn_test_unit(kind, 0, a);
                    g.units.get_mut(&uid).unwrap().moves_left = g.unit_max_moves(uid);
                    let began = std::time::Instant::now();
                    let road = g.route_preview(uid, b);
                    spent += began.elapsed();
                    asked += 1;
                    if let (Some(road), Some(best)) = (road, fastest(&g, uid, b)) {
                        let (planned, best) = (road.last().unwrap().1 + 1, best + 1);
                        let walked = marched(&mut g, uid, b);
                        let s = sums.entry((kind, sails)).or_default();
                        s[4] += u32::from(walked.is_none());
                        if let Some(walked) = walked {
                            for (at, more) in [1, planned, best, walked].into_iter().enumerate() {
                                s[at] += more;
                            }
                            s[5] += u32::from(walked > best);
                        }
                    }
                    g.remove_unit(uid);
                }
            }
        }
    }
    for ((kind, sails), [n, planned, best, walked, lost, slower]) in sums {
        let over = |turns: u32| 100.0 * (f64::from(turns) / f64::from(best) - 1.0);
        println!(
            "WASTE quick {quick:5} {kind:9} sails {sails:5} {n:3} trips of {:.2} turns at best: planned {:+.1}%, walked {:+.1}%, {:.0}% of walks slower, {lost} never arrive",
            f64::from(best) / f64::from(n), over(planned), over(walked), 100.0 * f64::from(slower) / f64::from(n)
        );
    }
    println!("WASTE quick {quick:5} {:.1} microseconds a road", spent.as_secs_f64() * 1e6 / f64::from(asked));
}
