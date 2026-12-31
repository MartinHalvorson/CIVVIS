//! Known river banks and visible units on a simulated FFA planning board.

use crate::game::{Game, Units};
use std::borrow::Cow;
use std::collections::BTreeSet;
use std::sync::Arc;

impl Game {
    /// The simultaneous cursor refreshes one seat at a time. A rival
    /// waiting for upkeep still has last turn's remaining movement, spent
    /// attacks and flags. Give all observed opponents a fresh allowance
    /// using only the troops, modifiers and terrain visible here.
    pub(super) fn estimate_ffa_readiness(&mut self, pid: usize) {
        if !self.simulated_cpl_ffa() {
            return;
        }
        let estimates: Vec<_> = self
            .units
            .values()
            .filter(|u| u.owner != pid)
            .map(|u| {
                (
                    u.id,
                    self.unit_max_moves(u.id),
                    self.unit_max_attacks(u.id),
                    self.formation_enters_enemy_zoc(u.id, u.pos),
                )
            })
            .collect();
        if estimates.is_empty() {
            return;
        }
        // These are initial readings. Updating through the action path
        // would mark every visible unit as touched in the submitted plan.
        let mut shown = Arc::unwrap_or_clone(std::mem::take(&mut self.units).0);
        for (id, moves, attacks, in_zone) in estimates {
            let u = Arc::make_mut(shown.get_mut(&id).unwrap());
            u.moves_left = moves;
            u.attacks_left = attacks;
            u.started_turn_in_zoc = in_zone;
            u.acted = false;
            u.moved = false;
            u.zoc_stopped = false;
            u.escorted_zoc = false;
            // The flag shows promotions, without the owner's XP progress.
            u.xp = 0;
        }
        self.units = Units::from_shared_map(shown);
    }

    /// Run on the decision copy after its visible and remembered tiles
    /// have been filled. The Climate screen gives global readings, but no
    /// starting forest census or list of which ice will melt in each phase.
    pub(super) fn hide_ffa_map_history(&mut self) {
        // What lies under the polar ice is not a reading any screen gives.
        self.map.polar_land = Default::default();
        if !self.simulated_cpl_ffa() {
            return;
        }
        self.forest_at_start = 0;
        self.map.polar_thaw = Default::default();

        // A map without recorded rivers already derives its floodplains
        // from the redacted tiles. Generated rivers carry their own lists.
        let Cow::Borrowed(rivers) = self.map.floodplains() else {
            return;
        };
        let mut known = Vec::new();
        for river in rivers {
            // Touching rivers can each take a Dam. Keep them separate,
            // and split one river wherever its connection is hidden.
            let mut remaining: BTreeSet<_> = river
                .iter()
                .copied()
                .filter(|&pos| {
                    self.map
                        .get(pos)
                        .is_some_and(|tile| tile.terrain != "unknown" && tile.is_floodplain())
                })
                .collect();
            while let Some(start) = remaining.pop_first() {
                let mut patch = vec![start];
                let mut next = 0;
                while let Some(&pos) = patch.get(next) {
                    next += 1;
                    patch.extend(self.nbrs(pos).into_iter().filter(|p| remaining.remove(p)));
                }
                patch.sort_unstable();
                known.push(patch);
            }
        }
        // Neither the generation order nor a second hidden tributary
        // with exactly the same exposed bank is a map observation.
        known.sort_unstable();
        known.dedup();
        self.map.set_floodplains(known);
    }
}

#[cfg(test)]
mod tests;
