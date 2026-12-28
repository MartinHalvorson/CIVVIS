//! The Premier League Amani restriction follows the city-state. It is
//! independent of how long she worked there before the player moved her.
use super::*;

const REST: i64 = 5;

fn key(minor: usize) -> String {
    format!("cpl_amani_departed:{minor}")
}

impl Game {
    /// Voluntary moves include replacing Amani with another Governor. An
    /// ejection by a rival spy calls governors_leave directly and is exempt.
    pub(in crate::game) fn vacate_governor_post(&mut self, pid: usize, cid: u32) {
        let watch = if self.base_ruleset == BaseRuleset::CplPractice
            && self.players[pid]
                .governor_roster
                .get("amani")
                .is_some_and(|state| state.city == Some(cid))
        {
            self.cities.get(&cid).map(|c| c.owner).filter(|&minor| {
                self.players[minor].is_city_state() && self.suzerain_of(minor) == Some(pid)
            })
        } else {
            None
        };
        self.governors_leave(pid, cid);
        // Compare on the two sides of this one mutation. Another player's
        // later Envoy, war or world congress vote cannot start the clock.
        if let Some(minor) = watch {
            if self.suzerain_of(minor) != Some(pid) {
                self.players[pid]
                    .counters
                    .insert(key(minor), i64::from(self.turn));
            }
        }
    }

    pub(super) fn amani_return_blocked(&self, pid: usize, governor: Name, minor: usize) -> bool {
        self.base_ruleset == BaseRuleset::CplPractice
            && governor == crate::name!("amani")
            && self.players[pid]
                .counters
                .get(&key(minor))
                .is_some_and(|left| i64::from(self.turn) <= left + REST)
    }
}

#[cfg(test)]
mod tests;
