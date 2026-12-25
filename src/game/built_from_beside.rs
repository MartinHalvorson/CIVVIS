//! `BuildOnAdjacentPlot`: the Ski Resort, the Mountain Tunnel and Qhapaq Ñan
//! go on a mountain, and the unit that builds one stands beside it. Nobody
//! ever stands on the peak. In 330 live games all 110 of our own Ski Resorts
//! were built from the next tile, no Builder was ever seen on a mountain, and
//! the host refused every order to walk onto one.

use super::*;
use crate::shared_sort::SharedSort;

impl Game {
    /// Whether `site` is ground no unit stands on, so that whoever improves
    /// it works from the next tile.
    pub(crate) fn worked_from_beside(&self, site: Pos) -> bool {
        self.map.get(site).is_some_and(|tile| {
            self.rules
                .terrains
                .get_interned(tile.terrain)
                .is_some_and(|terrain| !terrain.passable && !terrain.unknown)
        })
    }

    /// Whether there is land to stand on for work at `site`. A peak inside a
    /// range, with mountains or water all round, has none.
    pub(crate) fn has_ground_to_work(&self, site: Pos) -> bool {
        !self.worked_from_beside(site)
            || self.nbrs(site).into_iter().any(|pos| {
                self.map
                    .get(pos)
                    .is_some_and(|tile| self.rules.is_passable(tile) && !self.rules.is_water(tile))
            })
    }

    /// The improvements `uid` could build now on the tiles beside it.
    pub fn improvements_beside(&self, pid: usize, uid: u32) -> Vec<(Pos, Name)> {
        let Some(unit) = self.units.get(&uid) else {
            return Vec::new();
        };
        let builds = &self.rules.units[unit.kind].builds;
        let builder = unit.kind == "builder";
        if unit.owner != pid
            || unit.charges <= 0
            || unit.moves_left <= 0.0
            || (!builder && builds.is_empty())
        {
            return Vec::new();
        }
        let mut out = Vec::new();
        for pos in self.nbrs(unit.pos) {
            if !self.worked_from_beside(pos) {
                continue;
            }
            let names = self.valid_improvements_where(pid, pos, |name, spec| {
                spec.is_some_and(|spec| {
                    spec.build_on_adjacent_plot
                        && (builds.contains(&name) || (builder && spec.builder_buildable))
                })
            });
            out.extend(names.into_iter().map(|name| (pos, name)));
        }
        out
    }

    /// Whether `uid` already stands where it would work `site`.
    pub(crate) fn stands_to_work(&self, uid: u32, site: Pos) -> bool {
        let at = self.units[&uid].pos;
        at == site || (self.worked_from_beside(site) && self.wdist(at, site) == 1)
    }

    /// The tile `uid` should walk to for work on `site`: the site, or for a
    /// peak the nearest tile beside it that the unit can reach and stop on.
    pub(crate) fn ground_to_work(&self, uid: u32, site: Pos) -> Option<Pos> {
        if !self.worked_from_beside(site) {
            return Some(site);
        }
        let at = self.units[&uid].pos;
        let mut beside: Vec<Pos> = self
            .nbrs(site)
            .into_iter()
            .filter(|pos| *pos == at || self.can_stop(uid, *pos))
            .collect();
        beside.sort_by_key_shared(|pos| (self.wdist(at, *pos), *pos));
        beside
            .into_iter()
            .find(|pos| *pos == at || self.route_step(uid, *pos, 0).is_some())
    }

    /// The order by which `uid`, standing where it would work `site`, builds
    /// `improvement` there.
    pub(crate) fn improve_order(&self, uid: u32, improvement: Name, site: Pos) -> Action {
        if self.units[&uid].pos == site {
            Action::Improve {
                unit: uid,
                improvement,
            }
        } else {
            Action::ImproveBeside {
                unit: uid,
                improvement,
                pos: site,
            }
        }
    }
}

#[cfg(test)]
mod tests;
