//! What a camp's Scout reports, and how a camp comes by its next one.
//!
//! Neither rule is in a shipped file: both are read from the game's own
//! library (docs/FIDELITY.md, "What a Barbarian camp does with a report").

use super::*;
use crate::game::city::parks::is_unimproved;

/// `BARBARIAN_MAX_THROTTLE_PER_RAID`: the turns for which a civilization once
/// reported is not reported again, on the lowest difficulty.
const MOST_TURNS_BETWEEN_REPORTS: u32 = 18;
/// `BARBARIAN_LOWER_THROTTLE_PER_DIFFICULTY`: what each level takes off them.
/// From Immortal up nothing is left.
const FEWER_TURNS_PER_LEVEL: u32 = 3;
/// A camp without a Scout raises one on the fifth turn it waits for it, at any
/// speed. The library holds the number.
const TURNS_WITHOUT_A_SCOUT: u32 = 5;

impl Game {
    /// The turns for which nobody reports a civilization again.
    fn turns_between_reports(&self) -> u32 {
        let level = self.barbarian_spec().order as u32;
        MOST_TURNS_BETWEEN_REPORTS.saturating_sub(FEWER_TURNS_PER_LEVEL * level)
    }

    /// Whose land `at` is, if it holds an improvement or a district, finished
    /// or not: what a Scout has news of. The City Center is a district.
    fn worked_land(&self, at: Pos) -> Option<(Pos, usize)> {
        let tile = self.map.get(at)?;
        let city = self.cities.get(&tile.owner_city?)?;
        let news = !is_unimproved(tile)
            || tile.district.is_some()
            || tile.district_foundation.is_some()
            || tile.wonder.is_some()
            || tile.wonder_foundation.is_some()
            || city.pos == at;
        news.then_some((city.pos, city.owner))
    }

    /// The city `scout` has news of from where it stands: that of the nearest
    /// such land it sees, if it belongs to a full civilization nobody has
    /// reported lately. Units are no news, a Settler alone included. Every
    /// civilization it sees is then left alone for a while, whether or not the
    /// Scout had room for the news.
    pub(super) fn what_the_scout_reports(&mut self, scout: u32) -> Option<Pos> {
        let from = self.units.get(&scout)?.pos;
        let mut news: Vec<((i32, Pos), Pos, usize)> = self
            .unit_visible_tiles(scout)
            .into_iter()
            .filter_map(|at| {
                let (city, owner) = self.worked_land(at)?;
                let known = self
                    .barb_report_pause
                    .get(&owner)
                    .is_some_and(|until| self.turn < *until);
                let player = &self.players[owner];
                (player.alive && player.is_major() && !known)
                    .then(|| ((self.wdist(from, at), at), city, owner))
            })
            .collect();
        news.sort_by_key_shared(|(near, _, _)| *near);
        let pause = self.turns_between_reports();
        if pause > 0 {
            for (_, _, owner) in &news {
                self.barb_report_pause.insert(*owner, self.turn + pause);
            }
        }
        news.first().map(|(_, city, _)| *city)
    }

    /// Every camp that has waited long enough for a Scout raises one. A turn on
    /// which the camp raises a soldier (`busy`) does not count.
    pub(super) fn raise_missing_scouts(&mut self, barbarian: usize, busy: &BTreeSet<Pos>) {
        for camp in self.barb_camps.keys().copied().collect::<Vec<_>>() {
            if self.barb_scout_homes.values().any(|home| *home == camp) {
                if let Some(plans) = self.barb_plans.get_mut(&camp) {
                    plans.scoutless = 0;
                }
                continue;
            }
            if busy.contains(&camp) {
                continue;
            }
            let plans = self.barbarian_plans(camp);
            plans.scoutless += 1;
            if plans.scoutless < TURNS_WITHOUT_A_SCOUT {
                continue;
            }
            plans.scoutless = 0;
            let kind = self.barbarian_recon_unit(self.barbarian_camp_tribe(camp));
            if let Some(unit) = self.spawn_barbarian_camp_recon(kind.as_str(), barbarian, camp) {
                self.barb_scout_homes.insert(unit, camp);
            }
        }
    }
}

#[cfg(test)]
#[path = "scout_report_tests.rs"]
mod tests;
