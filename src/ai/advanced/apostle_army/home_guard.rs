//! Keep distant spreaders on course when four local Apostles have picked
//! the same intruder and one can finish it immediately. On Sweden 062147Z,
//! fourteen Apostles chased one three-HP unit at (59, 32) on turn 145.

use super::*;

impl AdvancedAi {
    /// Only the long diversion of an ordinary spreader in peace is optional.
    /// Nearby Apostles, Debaters and the last-charge army still hunt.
    /// Recheck the same target as units move. A second enemy may draw
    /// away one of the guards and leave this one needing help.
    pub(super) fn home_guard_covers(&self, g: &Game, pid: usize, uid: u32, prey: Pos) -> bool {
        // A war can take a guard off the board before the next
        // decision. Keep the existing response until peace returns.
        if g.wdist(g.units[&uid].pos, prey) <= HUNT_REACH
            || g.players.iter().any(|r| {
                r.id != pid
                    && r.alive
                    && !r.is_minor
                    && !r.is_barbarian
                    && !r.is_free_city
                    && g.is_at_war(pid, r.id)
            })
        {
            return false;
        }
        let mut guards = 0;
        let mut can_finish = false;
        for ally in g.units.values() {
            if ally.owner != pid
                || ally.kind != "apostle"
                || ally.hp <= RETREAT_FLOOR
                || ally.religion != g.players[pid].religion
                || g.wdist(ally.pos, prey) > HUNT_REACH
            {
                continue;
            }
            let local = !ally.promotions.contains(&crate::name!("debater"))
                && !self.keeps_its_last_charge(g, pid, ally.id);
            if self.army_prey(g, pid, ally.id, local) == Some(prey) {
                guards += 1;
                // A projected hit beyond the unit's remaining movement
                // does not settle the fight. Use the same entry test as
                // theological combat, including rough terrain and water.
                if !can_finish
                    && ally.moves_left > 0.0
                    && g.wdist(ally.pos, prey) == 1
                    && g.theological_target_open(ally.id, prey)
                {
                    let fight = if self.theology_fights_count_the_host_edge {
                        g.theological_exchange_with_host_edge(ally.id, prey)
                    } else {
                        g.theological_exchange_preview(ally.id, prey)
                    };
                    can_finish = fight.is_some_and(|(dealt, _, hp)| {
                        hp <= RETREAT_FLOOR && dealt >= f64::from(hp) * ROLL_MARGIN
                    });
                }
                // Keep three local backups even if the finisher is diverted.
                if guards >= 4 && can_finish {
                    return true;
                }
            }
        }
        false
    }
}

#[cfg(test)]
mod tests;
