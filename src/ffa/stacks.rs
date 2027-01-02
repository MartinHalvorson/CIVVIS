//! Resolve visible stacks before any other practice orders. Both arms and
//! every major follow the same rule, even if no shot is planned. This is
//! a decision on the acting player's disposable board.
use civvis::game::{Action, Game};
use civvis::shared_sort::SharedSort;
use civvis::simultaneous::{OrderOutcome, OrderReceipt};
use std::collections::BTreeMap;

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Layer {
    Land,
    Sea,
    Support,
    Religious,
}
fn layer(v: &Game, id: u32) -> Option<Layer> {
    let spec = &v.rules.units[v.units[&id].kind];
    match (spec.class.as_str(), spec.domain.as_deref()) {
        (_, Some("air")) => None,
        ("military", Some("sea")) => Some(Layer::Sea),
        ("military", _) => Some(Layer::Land),
        ("support", _) => Some(Layer::Support),
        ("religious", _) => Some(Layer::Religious),
        _ => None,
    }
}

fn crowded(v: &Game, pid: usize) -> Vec<Vec<u32>> {
    let mut groups = BTreeMap::new();
    for uid in v.player_unit_ids(pid) {
        let pos = v.units[&uid].pos;
        if v.unit_ids_at(pos).len() < 2 {
            continue;
        }
        if let Some(class) = layer(v, uid) {
            groups
                .entry((pos, class))
                .or_insert_with(Vec::new)
                .push(uid);
        }
    }
    groups.retain(|_, members| members.len() > 1);
    if groups.is_empty() {
        return Vec::new();
    }
    let foes = v
        .players
        .iter()
        .filter(|p| {
            p.alive && (p.is_major() || p.is_city_state()) && p.id != pid && v.is_at_war(pid, p.id)
        })
        .flat_map(|p| v.player_unit_ids(p.id))
        .filter(|&uid| {
            matches!(layer(v, uid), Some(Layer::Land | Layer::Sea))
                && v.player_can_see(pid, v.units[&uid].pos)
                && v.unit_visible_to(uid, pid)
        })
        .map(|uid| v.units[&uid].pos)
        .collect::<Vec<_>>();
    if foes.is_empty() {
        return Vec::new();
    }
    let mut bases = Vec::new();
    for id in v.player_city_ids(pid) {
        let c = &v.cities[&id];
        bases.push(c.pos);
        for (&district, &pos) in &c.districts {
            if district == "encampment"
                || v.rules
                    .districts
                    .get(district)
                    .and_then(|s| s.replaces)
                    .is_some_and(|k| k == "encampment")
            {
                bases.push(pos);
            }
        }
    }
    bases.retain(|&site| foes.iter().any(|&pos| v.map.distance(site, pos) <= 3));
    groups
        .into_iter()
        .filter_map(|((pos, _), units)| {
            bases
                .iter()
                .any(|&base| v.map.distance(base, pos) <= 3)
                .then_some(units)
        })
        .collect()
}

fn strength(v: &Game, uid: u32) -> f64 {
    let u = &v.units[&uid];
    v.unit_strength(u, true).max(v.unit_ranged_strength(u)) * f64::from(u.hp) / 100.
}

// Keep the stronger garrison. Prefer cover at home over exposing a
// wounded unit outside. Do not attack, take a civilian or plunder.
fn departures(v: &Game, pid: usize, ids: &[u32]) -> Vec<Action> {
    let mut moves = Vec::new();
    for &unit in ids {
        let u = &v.units[&unit];
        if u.moves_left <= 0. {
            continue;
        }
        for to in v.reachable(unit) {
            if u.pos == to
                || !v.player_can_see(pid, to)
                || v.unit_ids_at(to).iter().any(|id| v.units[id].owner != pid)
                || v.city_at(to).is_some_and(|c| v.cities[&c].owner != pid)
                || !v.can_stop(unit, to)
            {
                continue;
            }
            let dist = v.map.distance(u.pos, to);
            let zone = if v.in_enemy_zoc(pid, to) {
                100. + f64::from(100 - u.hp)
            } else {
                0.
            };
            let protected = if v.city_at(to).is_some() { 18. } else { 0. };
            let score = zone + strength(v, unit) + f64::from(dist) * 3. - protected;
            let action = if dist == 1 {
                Action::Move { unit, to }
            } else {
                Action::MoveTo { unit, to }
            };
            moves.push((score, action));
        }
    }
    moves.sort_by_shared(|a, b| a.0.total_cmp(&b.0));
    moves.into_iter().map(|(_, a)| a).collect()
}

fn leave(v: &mut Game, pid: usize, order: &Action) -> bool {
    let (Action::Move { unit, to } | Action::MoveTo { unit, to }) = *order else {
        return false;
    };
    v.apply(pid, order).is_ok() && v.units.get(&unit).is_some_and(|u| u.pos == to)
}

fn plan(v: &Game, pid: usize, group: &[u32]) -> Option<Vec<Action>> {
    for mv in departures(v, pid, group) {
        if leave(&mut v.speculative_clone(), pid, &mv) {
            return Some(vec![mv]);
        }
    }
    // An adjacent friendly blocker may be able to vacate a tile. Check
    // that both orders work together before tying up a second unit.
    let centre = v.units[&group[0]].pos;
    let blockers = v
        .map
        .disk(centre, 1)
        .into_iter()
        .filter(|&p| p != centre)
        .flat_map(|p| v.unit_ids_at(p))
        .copied()
        .filter(|&uid| v.units[&uid].owner == pid && layer(v, uid) == layer(v, group[0]))
        .collect::<Vec<_>>();
    for first in departures(v, pid, &blockers) {
        let mut test = v.speculative_clone();
        if !leave(&mut test, pid, &first) {
            continue;
        }
        for second in departures(&test, pid, group) {
            if leave(&mut test.speculative_clone(), pid, &second) {
                return Some(vec![first, second]);
            }
        }
    }
    let mut least = group.to_vec();
    least.sort_by_shared(|&a, &b| strength(v, a).total_cmp(&strength(v, b)));
    least.into_iter().find_map(|unit| {
        let order = Action::DisbandUnit { unit };
        v.speculative_clone()
            .apply(pid, &order)
            .is_ok()
            .then_some(vec![order])
    })
}

// None means the player started with no visible obligation. False means
// the group could not clear and the rest of this turn must be withheld.
pub fn separate(g: &mut Game, pid: usize) -> Option<bool> {
    let mut groups = crowded(g, pid);
    if groups.is_empty() {
        return None;
    }
    while let Some(group) = groups.first() {
        let Some(actions) = plan(g, pid, group) else {
            return Some(false);
        };
        for action in actions {
            if g.apply(pid, &action).is_err() {
                return Some(false);
            }
        }
        let next = crowded(g, pid);
        if next.iter().any(|ids| ids == group) {
            return Some(false);
        }
        groups = next;
    }
    Some(true)
}

// The caller wraps every major before its first planning or defense order.
// The host checks the committed prefix only after the whole cycle. No
// receipt returns to a controller.
pub struct First {
    pub inner: Box<dyn civvis::ai::Ai + Send>,
    pub reports: std::sync::mpsc::Sender<Receipt>,
}

pub struct Receipt {
    turn: u32,
    seat: usize,
    clear: bool,
    orders: Vec<Action>,
}

impl civvis::ai::Ai for First {
    fn uses_player_observation(&self) -> bool {
        self.inner.uses_player_observation()
    }

    fn set_fog_honest(&mut self, on: bool) {
        self.inner.set_fog_honest(on);
    }

    fn kept_yields_mode(&self) -> civvis::ai::player::ViewYields {
        self.inner.kept_yields_mode()
    }

    fn attach_journal(&mut self, journal: civvis::reasoning::Journal) {
        self.inner.attach_journal(journal);
    }

    fn take_turn(&mut self, g: &mut Game, seat: usize) {
        let start = g.log.len();
        let turn = g.turn;
        if let Some(clear) = separate(g, seat) {
            let orders = g
                .log
                .since(start)
                .take_while(|(who, _)| *who == seat)
                .map(|(_, a)| a.clone())
                .collect();
            let _ = self.reports.send(Receipt {
                turn,
                seat,
                clear,
                orders,
            });
            if !clear {
                return;
            }
        }
        self.inner.take_turn(g, seat);
    }
}

impl Receipt {
    pub(super) fn confirm(
        &self,
        receipts: &[OrderReceipt],
        cap: Option<std::num::NonZeroUsize>,
    ) -> serde_json::Value {
        let submitted = self
            .orders
            .len()
            .min(cap.map_or(usize::MAX, std::num::NonZeroUsize::get));
        // Test every slot, including the ones the host could not
        // execute. A later identical action cannot satisfy a dropped order.
        let mut actual = receipts
            .iter()
            .filter(|r| r.turn == self.turn && r.seat == self.seat);
        let matched = self
            .orders
            .iter()
            .take(submitted)
            .enumerate()
            .all(|(i, a)| {
                actual.next().is_some_and(|receipt| {
                    receipt.index == i
                        && receipt.planned == *a
                        && receipt.bound.is_some()
                        && receipt.outcome == OrderOutcome::Committed
                })
            });
        serde_json::json!({
            "turn":self.turn,"seat":self.seat,"orders":self.orders,"submitted":submitted,
            "cleared_in_plan":self.clear,"matched_prefix":matched,
            "review":!self.clear || submitted<self.orders.len() || !matched,
        })
    }
}

#[cfg(test)]
mod tests;
