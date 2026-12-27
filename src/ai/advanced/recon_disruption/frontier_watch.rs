//! Cover the last hill on the rival's approach to a site we are already
//! settling. In civvis-bonus-20261225T065549Z our Scout walked away from
//! (13,15). A rival Settler reappeared there on turn 23 and founded next to
//! our target (13,16). By then the Scout could no longer intervene.
use super::{AdvancedAi, Game, Pos};
use crate::{name, think};

impl AdvancedAi {
    // The border can be all the host has reported. Do not infer a city in
    // the fog. With known ownership, exclude allies, teammates and minors.
    fn settlement_approach(g: &Game, pid: usize, site: Pos, stand: Pos) -> bool {
        let explored = &g.players[pid].explored;
        let land = |p| {
            explored.contains(&p)
                && g.map
                    .get(p)
                    .is_some_and(|t| g.rules.is_passable(t) && !g.rules.is_water(t))
        };
        g.wdisk(stand, 2).into_iter().any(|at| {
            let distance = g.wdist(stand, at);
            if distance == 0 || g.wdist(site, at) <= distance || !explored.contains(&at) {
                return false;
            }
            let reported = g.unseen_major_borders.contains(&at)
                && (g.closed_borders.contains(&at)
                    || !(0..g.players.len()).any(|other| other != pid && g.are_allied(pid, other)));
            let known = g
                .map
                .get(at)
                .and_then(|t| t.owner_city)
                .and_then(|id| g.cities.get(&id))
                .is_some_and(|city| {
                    explored.contains(&city.pos)
                        && Self::disruption_rival(g, pid, city.owner)
                        && !g.are_allied(pid, city.owner)
                });
            // A border on the other side of a solid ridge is no approach.
            (reported || known)
                && land(at)
                && (distance == 1
                    || g.nbrs(stand)
                        .into_iter()
                        .any(|p| g.wdist(p, at) == 1 && land(p)))
        })
    }

    /// One local Scout may hold a legal founding tile beside a mountain.
    /// The clock belongs to our Settler, so re-reading the board, losing
    /// sight of an opponent or choosing another hill cannot extend it.
    pub(super) fn watch_settlement_pass(
        &mut self,
        g: &mut Game,
        pid: usize,
        uid: u32,
    ) -> Option<bool> {
        if self.settler_targets.is_empty()
            || !self.distance_scout_available(g, pid, uid)
            || !self.ready_to_intercept(g, pid, uid)
            || self.recon_disruption.blocks.contains_key(&uid)
            || Self::at_non_barbarian_war(g, pid)
        {
            return None;
        }
        let here = g.units.get(&uid)?.pos;
        let mut visible = None;
        let mut danger = None;
        for (&settler, &site) in &self.settler_targets {
            if g.wdist(here, site) > 2
                || self
                    .settler_walk_started
                    .get(&settler)
                    .is_none_or(|&first| g.turn.saturating_sub(first) >= 3)
                || !g.units.get(&settler).is_some_and(|u| {
                    u.owner == pid && u.kind == "settler" && (1..=5).contains(&g.wdist(u.pos, site))
                })
                || !Self::post_stands(g, pid, site)
                || g.blocked_city_sites.contains(&site)
            {
                continue;
            }
            let sight = visible.get_or_insert_with(|| self.battlefront_visibility(g, pid));
            // A guard already at the site needs no relief from exploration.
            if !g.sees(sight, site)
                || g.wdisk(site, 1).into_iter().any(|p| {
                    g.unit_ids_at(p).iter().any(|&other| {
                        let u = &g.units[&other];
                        other != uid && u.owner == pid && g.rules.units[u.kind].class == "military"
                    })
                })
            {
                continue;
            }
            let stand = g
                .nbrs(site)
                .into_iter()
                .filter(|&at| {
                    g.wdist(here, at) <= 1
                        && g.sees(sight, at)
                        && !g.blocked_city_sites.contains(&at)
                        && !g.fallout_at(at)
                        && g.map.get(at).is_some_and(|tile| {
                            tile.hills
                                && tile.owner_city.is_none()
                                && g.terrain_allows_founding(tile)
                        })
                        && !self
                            .recon_disruption
                            .blocks
                            .values()
                            .any(|&tile| tile == at)
                        && !self
                            .recon_disruption
                            .pickets
                            .iter()
                            .any(|(&other, &tile)| other != uid && tile == at)
                        && !g
                            .unit_ids_at(at)
                            .iter()
                            .any(|&other| g.units[&other].owner == pid && other != uid)
                        && g.nbrs(at).into_iter().any(|p| {
                            g.players[pid].explored.contains(&p)
                                && g.map
                                    .get(p)
                                    .is_some_and(|tile| tile.terrain == name!("mountain"))
                        })
                        && Self::settlement_approach(g, pid, site, at)
                        && !g.cities.values().any(|city| {
                            g.players[pid].explored.contains(&city.pos)
                                && g.founding_conflict(at, city.pos)
                        })
                        && g.path_to(uid, at).is_some()
                        && !danger
                            .get_or_insert_with(|| self.danger_field(g, pid, true))
                            .reaches_tile(at)
                })
                .min_by_key(|&at| (at != here, at));
            let Some(at) = stand else { continue };
            if let Some(acted) = self.native_capital_observer_step(g, pid, uid) {
                return Some(acted);
            }
            if at == here || self.base.path_walk_to(g, pid, uid, at) {
                think!(self.journal(), Military, Detail,
                    "Scout {uid} watches the approach to our Settler";
                    "holding a hill beside a mountain at {at:?} while our Settler approaches {site:?}"; at);
                return Some(at != here);
            }
        }
        None
    }
}

#[cfg(test)]
mod tests;
