//! Premier League Season 6, Multiple unique improvements in a city.
//! The Builder and tile-swap checks cannot see a later founding that
//! takes one limited improvement from each of two neighboring cities.

use super::*;
use crate::setup::BaseRuleset;

#[cfg(test)]
mod tests;

impl Game {
    /// A pillaged improvement still occupies its slot. The new City Center
    /// clears its own improvement before taking any neighboring plots.
    fn limited_improvement(&self, pos: Pos) -> Option<Name> {
        let name = self.map.tiles[&pos].improvement?;
        self.rules
            .improvements
            .get(name)?
            .one_per_city
            .then_some(name)
    }

    pub(crate) fn league_improvements_fit(&self, pid: usize, site: Pos) -> bool {
        if self.base_ruleset != BaseRuleset::CplPractice || !self.league_team_seat(pid) {
            return true;
        }
        let mut kinds = Vec::new();
        let mut ring = 0;
        for pos in self.nbrs(site) {
            let tile = &self.map.tiles[&pos];
            // claim_opening_land takes only unowned tiles and the owner's
            // own plots without a district, wonder or construction site.
            if let Some(cid) = tile.owner_city {
                if tile.district.is_some()
                    || tile.wonder.is_some()
                    || tile.is_a_building_site()
                    || self.cities.get(&cid).is_none_or(|city| city.owner != pid)
                {
                    continue;
                }
            }
            ring += 1;
            if let Some(kind) = self.limited_improvement(pos) {
                if kinds.contains(&kind) {
                    return false;
                }
                kinds.push(kind);
            }
        }
        // Mother Russia, Religious Settlements and incomplete first rings
        // can also pick up improvements left on unowned land. Only run the
        // full founding forecast when the reachable plots could conflict.
        let extra = self.opening_tiles(pid).saturating_sub(ring);
        if extra == 0 {
            return true;
        }
        for pos in self.wdisk(site, (1 + extra).min(5) as i32) {
            if self.map.tiles[&pos].owner_city.is_some() || self.wdist(pos, site) <= 1 {
                continue;
            }
            let Some(kind) = self.limited_improvement(pos) else {
                continue;
            };
            if kinds.contains(&kind) {
                let mut forecast = self.speculative_clone();
                let cid = forecast.stand_city(pid, site);
                kinds.clear();
                for &plot in &forecast.cities[&cid].owned_tiles {
                    if let Some(taken) = forecast.limited_improvement(plot) {
                        if kinds.contains(&taken) {
                            return false;
                        }
                        kinds.push(taken);
                    }
                }
                return true;
            }
            kinds.push(kind);
        }
        true
    }
}
