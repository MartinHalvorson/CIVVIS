//! Evaluate a next-turn strike only when a candidate could need it.

use super::*;
use crate::ai::IncomingDamage;
use std::cell::OnceCell;
use std::rc::Rc;

// The thread-local table and each open frame share these projections. A
// retained raw Arc is both the first answer and the invalidation key.
struct Projection {
    id: u32,
    raw: Option<Arc<EnvelopeReach>>,
    bounds: Option<(Pos, i32)>,
    combined: OnceCell<Arc<EnvelopeReach>>,
}

impl Projection {
    fn complete(&self, g: &Game, pid: usize) -> &EnvelopeReach {
        self.combined.get_or_init(|| {
            EnvelopeReach::including_strikes(
                self.raw.as_ref(),
                crate::ai::advanced::movement_strike_reach(g, pid, self.id),
            )
        })
    }

    #[cfg(test)]
    fn covers(&self, g: &Game, pid: usize, pos: Pos) -> bool {
        self.covers_with_width(g, pid, pos, None)
    }

    fn covers_with_width(
        &self,
        g: &Game,
        pid: usize,
        pos: Pos,
        flat_cylinder_width: Option<i32>,
    ) -> bool {
        if let Some(reach) = self.combined.get() {
            return reach.contains(&pos);
        }
        // The raw flood can pass through units. A fresh-turn approach
        // cannot travel farther. Even a stop in enemy control that leaves
        // movement to attack is in that flood. The sight disk also includes
        // the attack range from its farthest tile. See envelope_board_change.
        if let Some((origin, radius)) = self.bounds {
            let out_of_range = if let Some(width) = flat_cylinder_width {
                crate::hex::wdistance(origin, pos, width) > radius
            } else {
                g.wdist_capped(origin, pos, radius) > radius
            };
            if out_of_range {
                return false;
            }
        }
        if self.raw.as_ref().is_some_and(|reach| reach.contains(&pos)) {
            return true;
        }
        self.complete(g, pid).contains(&pos)
    }
}

#[derive(Clone)]
pub(super) struct Projections(Rc<Vec<Rc<Projection>>>);

impl Projections {
    pub(super) fn retain(&mut self, visible: impl Fn(u32) -> bool) {
        Rc::make_mut(&mut self.0).retain(|row| visible(row.id));
    }

    pub(super) fn includes(&self, id: u32) -> bool {
        self.0.iter().any(|row| row.id == id)
    }

    pub(super) fn attackers<'a>(
        &'a self,
        g: &'a Game,
        pid: usize,
        pos: Pos,
    ) -> impl Iterator<Item = u32> + 'a {
        let flat_cylinder_width = (g.map.sphere().is_none()
            && g.map.topology == crate::world::Topology::Cylinder)
            .then_some(g.map.width);
        self.0.iter().filter_map(move |row| {
            row.covers_with_width(g, pid, pos, flat_cylinder_width)
                .then_some(row.id)
        })
    }

    pub(super) fn damage(&self, g: &Game, pid: usize, uid: u32, pos: Pos) -> IncomingDamage {
        BasicAi::incoming_damage_from(g, pid, uid, pos, self.attackers(g, pid, pos))
    }

    #[cfg(test)]
    pub(super) fn contents(&self, g: &Game, pid: usize) -> Vec<(u32, Vec<Pos>)> {
        self.0
            .iter()
            .map(|row| (row.id, row.complete(g, pid).iter().copied().collect()))
            .collect()
    }
}

#[derive(Default)]
pub(super) struct MovementReachCache {
    table: Option<(Arc<AttackEnvelopes>, Projections)>,
    enemies: crate::fast_map::FastMap<(usize, u32), Rc<Projection>>,
}

impl MovementReachCache {
    pub(super) fn project(&mut self, ai: &BasicAi, g: &Game, pid: usize) -> Projections {
        let source = ai.enemy_attack_envelopes(g, pid);
        if let Some((old, table)) = self.table.as_ref() {
            if Arc::ptr_eq(old, &source) {
                if ai.envelope_cache_across_own_moves {
                    for row in table.0.iter() {
                        row.complete(g, pid);
                    }
                }
                return table.clone();
            }
        }
        if self.enemies.len() > 1024 {
            self.enemies.clear();
        }
        let _memo = g.query_memo();
        let store = ai
            .enemy_envelope_cache
            .lock()
            .unwrap_or_else(|err| err.into_inner());
        let mut war = crate::ai::WarMemo::new(g, pid);
        let mut rows = Vec::with_capacity(source.len());
        // Both rosters are in unit id order. A locked unit can have no raw
        // reach but still attack on a fresh turn, so walk the whole roster.
        let mut raw = source.iter().peekable();
        for unit in g.units.values() {
            if unit.owner == pid || !war.at_war_with(unit.owner) {
                continue;
            }
            let spec = &g.rules.units[unit.kind];
            if spec.class != "military"
                || !(spec.is_melee_capable() || spec.has_ranged_attack())
                || !g.unit_detected_by(unit, pid)
            {
                continue;
            }
            let id = unit.id;
            while raw.peek().is_some_and(|(other, _)| *other < id) {
                raw.next();
            }
            let reach = raw
                .next_if(|(other, _)| *other == id)
                .map(|(_, reach)| reach);
            if let Some(reach) = reach {
                if let Some(hit) = self.enemies.get(&(pid, id)) {
                    if hit.raw.as_ref().is_some_and(|old| Arc::ptr_eq(old, reach)) {
                        if ai.envelope_cache_across_own_moves {
                            hit.complete(g, pid);
                        }
                        rows.push(Rc::clone(hit));
                        continue;
                    }
                }
            }
            let bounds = reach.and_then(|reach| {
                store
                    .get(&id)
                    .filter(|entry| Arc::ptr_eq(&entry.reach, reach))
                    .and_then(|entry| entry.sight)
            });
            let row = Rc::new(Projection {
                id,
                raw: reach.cloned(),
                bounds,
                combined: OnceCell::new(),
            });
            // Preserve the original read time when the evaluator deliberately
            // shares a snapshot across moves, or there is no trusted bound.
            if ai.envelope_cache_across_own_moves || bounds.is_none() {
                row.complete(g, pid);
            }
            if reach.is_some() {
                self.enemies.insert((pid, id), Rc::clone(&row));
            }
            rows.push(row);
        }
        let table = Projections(Rc::new(rows));
        self.table = Some((source, table.clone()));
        table
    }
}

#[cfg(test)]
mod tests;
