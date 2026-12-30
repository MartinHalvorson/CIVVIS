//! Paid early army for a private training opponent. Everything here is
//! computed from the acting player's ordinary view, including the remembered
//! location of previously seen towns. A declaration requires fresh sight.
use super::{Action, Borders, Game, Order, Terms};
use civvis::{game::Item, shared_sort::SharedSort, Pos};
use std::cmp::Reverse;

// Match the local population estimate used by ffa_tactics::assault.
// Occupation, age, governors and fresh towns can still change Loyalty.
fn holds(v: &Game, pid: usize, id: u32) -> bool {
    let c = &v.cities[&id];
    let (mut ours, mut theirs) = (0, 0);
    for t in v.cities.values() {
        if t.id == id {
            continue;
        }
        let w = (10 - v.wdist(t.pos, c.pos)).max(0) * t.pop;
        if t.owner == pid {
            ours += w;
        }
        if t.owner == c.owner {
            theirs += w;
        }
    }
    ours > 0 && ours + 10 * (c.pop - 1).max(1) >= theirs
}

fn field(v: &Game, pid: usize, id: u32) -> bool {
    let u = &v.units[&id];
    u.owner == pid
        && u.hp >= 65
        && u.linked_to.is_none()
        && !v.is_embarked(u)
        && v.rules.units[u.kind].is_land_soldier()
        && !v
            .unit_ids_at(u.pos)
            .iter()
            .any(|i| matches!(v.units[i].kind.as_str(), "builder" | "settler"))
}

fn line(v: &Game, pid: usize, id: u32) -> (usize, usize) {
    let town = v.cities[&id].pos;
    let (mut count, mut melee) = (0, 0);
    for uid in v.player_unit_ids(pid) {
        let u = &v.units[&uid];
        if v.wdist(u.pos, town) <= 3 && field(v, pid, uid) && v.city_at(u.pos).is_none() {
            count += 1;
            melee += usize::from(v.rules.units[u.kind].is_melee_capable());
        }
    }
    (count, melee)
}

pub(super) fn maintain(v: &Game, pid: usize, enemy: usize, focus: Option<u32>) -> bool {
    focus.and_then(|id| v.cities.get(&id)).is_some_and(|c| {
        if c.owner != enemy || !v.player_can_see(pid, c.pos) || !holds(v, pid, c.id) {
            return false;
        }
        let (n, m) = line(v, pid, c.id);
        n >= 2 && m > 0
    })
}

fn goal(v: &Game, pid: usize, previous: Option<u32>) -> Option<u32> {
    let homes = v.player_city_ids(pid);
    if homes.len() < 2 {
        return None;
    }
    v.cities
        .values()
        .filter_map(|c| {
            let rival = c.owner;
            if rival == pid
                || !v.players[rival].alive
                || !v.players[rival].is_major()
                || !v.has_met(pid, rival)
                || v.are_friends(pid, rival)
                || v.are_allied(pid, rival)
                || v.peace_treaty_until(pid, rival).is_some()
                || v.is_at_war(pid, rival)
            {
                return None;
            }
            let nearest = homes
                .iter()
                .map(|h| v.wdist(v.cities[h].pos, c.pos))
                .min()?;
            if nearest > 12 {
                return None;
            }
            let visible = v.player_can_see(pid, c.pos);
            let walls = if visible && c.wall_hp > 0 { 10 } else { 0 };
            let (units, melee) = line(v, pid, c.id);
            // More weight on keeping a freshly settled frontier town than
            // reaching a distant capital with no neighboring friendly cities.
            let score = if holds(v, pid, c.id) { 30 } else { 0 }
                + if previous == Some(c.id) { 7 } else { 0 }
                + if visible { 4 } else { 0 }
                + (units + melee).min(5) as i32
                - nearest * 2
                - walls;
            Some(((score, Reverse(c.id)), c.id))
        })
        .max()
        .map(|(_, id)| id)
}

fn clean(v: &Game, pid: usize, to: Pos) -> bool {
    v.player_can_see(pid, to)
        && v.map.get(to).is_some_and(|t| {
            !v.rules.is_unknown(t)
                && !v.rules.is_water(t)
                && t.owner_city
                    .is_none_or(|id| v.cities.get(&id).is_some_and(|c| c.owner == pid))
        })
        && v.units_at(to).is_empty()
        && v.city_at(to).is_none()
}

// The issued order must be a single bounded walk through visible,
// unoccupied, unclaimed or friendly land. Never cut through another
// player's territory even if future war or open borders would allow it.
fn approach(v: &Game, pid: usize, uid: u32, at: Pos) -> Option<Action> {
    let u = &v.units[&uid];
    let old = v.wdist(u.pos, at);
    if old <= 2 && v.city_at(u.pos).is_none() {
        return None;
    }
    let mut options = v
        .reachable(uid)
        .into_iter()
        .filter(|&to| {
            let d = v.wdist(to, at);
            d <= old && d >= 2 && (d < old || v.city_at(u.pos).is_some()) && clean(v, pid, to)
        })
        .collect::<Vec<_>>();
    options.sort_by_cached_key(|&to| {
        let d = v.wdist(to, at);
        let ready = d == 2
            && v.player_can_see(pid, at)
            && v.unit_attack_range(uid) >= 2
            && v.line_of_sight_from(to, at);
        (d, !ready, v.wdist(u.pos, to), to)
    });
    options
        .into_iter()
        .find(|&to| {
            v.route_preview(uid, to).is_some_and(|path| {
                !path.is_empty() && path.iter().all(|&(p, t)| t == 0 && clean(v, pid, p))
            })
        })
        .map(|to| Action::MoveTo { unit: uid, to })
}

fn training(v: &Game, pid: usize, at: Pos, melee: bool, terms: &Terms) -> Option<Action> {
    let mut best = None;
    for city in v.player_city_ids(pid) {
        let c = &v.cities[&city];
        if terms.training.contains_key(&city) || c.hp < 180 || c.captured_from.is_some() {
            continue;
        }
        if c.queue.first().is_some_and(|i| {
            matches!(i,
            Item::Unit{unit} if *unit=="settler"||v.rules.units[*unit].is_land_soldier())
                || matches!(i, Item::Wonder { .. })
        }) {
            continue;
        }
        let rate = v.city_yields(city).production;
        if rate < 4. {
            continue;
        }
        if c.queue
            .first()
            .is_some_and(|i| v.item_cost_for_city(pid, city, i) - c.production <= rate)
        {
            continue;
        }
        let d = v.wdist(c.pos, at);
        if d > 15 {
            continue;
        }
        for item in v.producible_items(pid, city) {
            let Item::Unit { unit } = item else {
                continue;
            };
            let spec = &v.rules.units[unit];
            if !spec.is_land_soldier() || spec.is_melee_capable() != melee || spec.siege {
                continue;
            }
            let cost = v.item_cost_for_city(pid, city, &item);
            let eta =
                (cost / (rate * v.item_prod_mult(pid, city, Some(&item))).max(1.)).ceil() as i32;
            if eta > 8 || eta + d / 2 > 13 {
                continue;
            }
            let strength = if melee {
                spec.strength
            } else {
                spec.ranged_attack_strength()
            };
            let score = strength.round() as i32 * 2 + (spec.moves.min(4.) as i32) * 2
                - 3 * eta
                - 2 * d
                - i32::from(!melee && spec.range < 2) * 12;
            let value = (score, Reverse(city), Reverse(unit));
            if best.as_ref().is_none_or(|(earlier, _)| value > *earlier) {
                best = Some((value, Action::Produce { city, item }));
            }
        }
    }
    best.map(|(_, a)| a)
}

impl Borders {
    pub(super) fn prepare(
        &mut self,
        v: &Game,
        pid: usize,
        limit: usize,
        terms: &mut Terms,
        orders: &mut Vec<Order>,
    ) -> Option<usize> {
        if limit <= orders.len() || v.at_war_with_a_major(pid) {
            return None;
        }
        self.muster = goal(v, pid, self.muster);
        let id = self.muster?;
        let city = &v.cities[&id];
        let target = city.pos;
        let rival = city.owner;
        terms.no_pact.insert(rival);
        let (near, close) = line(v, pid, id);
        let ready = near >= 4 && close >= 2;
        if v.turn >= 36
            && ready
            && holds(v, pid, id)
            && v.player_can_see(pid, target)
            && city.wall_hp <= 30
            && limit >= orders.len() + 5
        {
            return Some(rival);
        }
        let mut crew = v
            .player_unit_ids(pid)
            .into_iter()
            .filter(|&i| field(v, pid, i) && v.wdist(v.units[&i].pos, target) <= 15)
            .collect::<Vec<_>>();
        let priority = |id: &u32| {
            let u = &v.units[id];
            (
                v.wdist(u.pos, target),
                !v.rules.units[u.kind].is_melee_capable(),
                *id,
            )
        };
        crew.sort_by_shared(|a, b| priority(a).cmp(&priority(b)));
        let (mut fighters, mut bows) = (0, 0);
        for &i in &crew {
            if v.rules.units[v.units[&i].kind].is_melee_capable() {
                fighters += 1;
            } else {
                bows += 1;
            }
        }
        for home in v.player_city_ids(pid) {
            let c = &v.cities[&home];
            if let Some(item @ Item::Unit { unit }) = c.queue.first() {
                let spec = &v.rules.units[*unit];
                if spec.is_land_soldier() && v.wdist(c.pos, target) <= 15 {
                    terms.training.insert(home, item.clone());
                    if spec.is_melee_capable() {
                        fighters += 1;
                    } else {
                        bows += 1;
                    }
                }
            }
        }
        let mut preview = v.speculative_clone();
        let ceiling = (orders.len() + 7).min(limit.saturating_sub(3));
        if orders.len() < ceiling
            && v.players[pid].research.is_none()
            && !v.players[pid].techs.contains(&civvis::name!("archery"))
        {
            for tech in [civvis::name!("archery"), civvis::name!("animal_husbandry")] {
                if v.available_techs(pid).contains(&tech) {
                    let order = Action::Research { tech };
                    if preview.apply(pid, &order).is_ok() {
                        orders.push(Order::new(order, "arm_bows"));
                    }
                    break;
                }
            }
        }
        let size = 3;
        // The first melee and bow should come from two different cities
        // if possible. Leave one town free to continue peaceful expansion.
        if v.turn <= 51 && v.players[pid].gold_per_turn >= 0. {
            let slots = v.player_city_ids(pid).len().saturating_sub(1).min(2);
            while orders.len() < ceiling
                && terms.training.len() < slots
                && (fighters < size || bows < size)
            {
                let melee = fighters < size && (fighters <= bows || bows >= size);
                let Some(a) = training(&preview, pid, target, melee, terms) else {
                    break;
                };
                if preview.apply(pid, &a).is_err() {
                    break;
                }
                if let Action::Produce { city, item } = &a {
                    terms.training.insert(*city, item.clone());
                }
                if melee {
                    fighters += 1;
                } else {
                    bows += 1;
                }
                orders.push(Order::new(
                    a,
                    if melee { "train_melee" } else { "train_bow" },
                ));
            }
        }
        for unit in crew {
            if orders.len() >= ceiling {
                break;
            }
            let u = &preview.units[&unit];
            if u.moves_left <= 0. {
                continue;
            }
            if let Some(action) = approach(&preview, pid, unit, target) {
                if preview.apply(pid, &action).is_ok() {
                    if let Action::MoveTo { to, .. } = action {
                        terms.waiting.insert(unit, Some(to));
                    }
                    orders.push(Order::new(action, "approach_border"));
                    continue;
                }
            }
            let u = &preview.units[&unit];
            if preview.wdist(u.pos, target) <= 3 && preview.city_at(u.pos).is_none() {
                terms.waiting.insert(unit, None);
                if !u.fortified {
                    let a = Action::Fortify { unit };
                    if preview.apply(pid, &a).is_ok() {
                        orders.push(Order::new(a, "wait_for_support"));
                    }
                }
            }
        }
        None
    }
}
