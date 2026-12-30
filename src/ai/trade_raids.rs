//! Raiders on the trade roads.
//!
//! A combat unit that can reach an enemy Trader this turn, with movement left
//! when it gets there, walks onto its tile and plunders the route
//! (`Action::PlunderTradeRoute`). Barbarians do it anywhere in their raid ring,
//! city-states near home, and majors where no city fires on the way. The live
//! host's players did it about three times a game.

use super::*;

impl BasicAi {
    /// Plunders the Trade Route on this unit's tile, or takes one step toward
    /// one. Whether it did either.
    pub(crate) fn plunder_step(&self, g: &mut Game, pid: usize, uid: u32) -> bool {
        if !self.plunders_trade_routes
            || g.routes.is_empty()
            || g.rules.units[g.units[&uid].kind].class != "military"
            || g.units[&uid].moves_left <= 0.0
        {
            return false;
        }
        let traders = g.traders_open_to(pid);
        if traders.is_empty() {
            return false;
        }
        let here = g.units[&uid].pos;
        if traders.contains(&here) {
            return self.plunder_here(g, pid, uid);
        }
        let major = !self.barb && !self.minor;
        if major && self.has_a_post_to_keep(g, pid, uid) {
            return false;
        }
        // The Trader is a tile further on by next turn, so arriving counts only
        // with movement to spare.
        let reach = g.units[&uid].moves_left;
        let sight = g.player_vision_frame(pid);
        let home = (self.minor && !self.barb).then(|| Self::minor_home_of(g, uid));
        let under_fire = |g: &Game, pos: Pos| {
            major
                && g.cities.values().any(|city| {
                    Self::city_centre_strikes(g, pid, city, pos)
                        || Self::city_encampment_strikes(g, pid, city, pos)
                })
        };
        let goal = traders
            .into_iter()
            .map(|pos| (g.wdist(here, pos), pos))
            .filter(|&(distance, pos)| {
                f64::from(distance) < reach
                    && g.sees(&sight, pos)
                    && self.barbarian_target_allowed_for_controller(g, uid, pos)
                    && home.is_none_or(|home| {
                        home.is_some_and(|home| g.wdist(home, pos) <= MINOR_DEFENSE_RADIUS)
                    })
                    && !under_fire(g, pos)
            })
            .min();
        let Some((_, goal)) = goal else {
            return false;
        };
        let Some(next) = g
            .route_step(uid, goal, 0)
            .filter(|&next| g.can_move(uid, next) && !under_fire(g, next))
        else {
            return false;
        };
        if !self.path_move(g, pid, uid, next) {
            return false;
        }
        if next == goal {
            self.plunder_here(g, pid, uid);
        }
        true
    }

    fn plunder_here(&self, g: &mut Game, pid: usize, uid: u32) -> bool {
        let here = g.units[&uid].pos;
        let kind = g.units[&uid].kind.as_str();
        think!(self.journal, Military, Decision,
               "{kind} {uid} plunders a Trade Route";
               "an enemy Trader is on its tile: the route pays Gold now and \
                pays its owner nothing more";
               here);
        g.apply(pid, &Action::PlunderTradeRoute { unit: uid })
            .is_ok()
    }

    /// Whether this unit walks with one of our Settlers or is all that holds
    /// one of our cities.
    fn has_a_post_to_keep(&self, g: &Game, pid: usize, uid: u32) -> bool {
        let here = g.units[&uid].pos;
        let ours = |pos: Pos, wanted: &dyn Fn(&crate::game::Unit) -> bool| {
            g.unit_ids_at(pos)
                .iter()
                .any(|id| *id != uid && g.units[id].owner == pid && wanted(&g.units[id]))
        };
        g.nbrs(here)
            .into_iter()
            .chain([here])
            .any(|pos| ours(pos, &|unit| unit.kind == "settler"))
            || g.city_at(here).is_some_and(|cid| {
                g.cities[&cid].owner == pid
                    && !ours(here, &|unit| g.rules.units[unit.kind].class == "military")
            })
    }
}

#[cfg(test)]
mod tests;
