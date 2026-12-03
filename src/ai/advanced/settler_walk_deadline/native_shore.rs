//! Bring a native opening Settler ashore after it starts repeating coastal
//! positions, without shortening a crossing that still makes progress.

use super::super::SETTLER_STEP_RISK_LIMIT;
use super::*;
use std::collections::VecDeque;

const SHORE_WINDOW: usize = 8;
const SHORE_CLUSTER: i32 = 3;
const LANDING_MAX_FROM_CITY: i32 = 7;
const SHORE_SITE_RADIUS: i32 = 3;

#[derive(Clone, Debug, Default)]
pub(in crate::ai::advanced) struct NativeShoreWatch {
    water: VecDeque<(u32, Pos)>,
    landing: Option<Landfall>,
}

#[derive(Clone, Copy, Debug)]
struct Landfall {
    site: Pos,
    expected: Pos,
    issued: u32,
}

impl Landfall {
    fn follows(self, turn: u32, pos: Pos) -> bool {
        self.expected == pos && turn.saturating_sub(self.issued) <= 1
    }
}

impl NativeShoreWatch {
    fn see_water(&mut self, turn: u32, pos: Pos) {
        if let Some((last, _)) = self.water.back() {
            if *last == turn {
                return;
            }
            if last.checked_add(1) != Some(turn) {
                self.water.clear();
            }
        }
        if self.water.len() == SHORE_WINDOW {
            self.water.pop_front();
        }
        self.water.push_back((turn, pos));
    }

    fn loops(&self, g: &Game) -> bool {
        let Some((_, current)) = self.water.back() else {
            return false;
        };
        self.water.len() == SHORE_WINDOW
            && self
                .water
                .iter()
                .all(|&(_, pos)| g.wdist(*current, pos) <= SHORE_CLUSTER)
            && self.water.iter().enumerate().any(|(idx, &(_, pos))| {
                idx >= 2
                    && self.water[idx - 1].1 != pos
                    && self
                        .water
                        .iter()
                        .take(idx - 1)
                        .any(|&(_, before)| before == pos)
            })
    }
}

impl AdvancedAi {
    fn native_shore_profile(&self, g: &Game, pid: usize) -> bool {
        let v = &g.victory_conditions;
        self.settler_walk_deadline
            && self.settlement_safety
            && self.formationless_settler_escort()
            && pid == crate::game::MIRRORED_SEAT
            && !g.host_observed.is_empty()
            && g.game_speed == crate::setup::GameSpeed::Online
            && v.domination
            && v.score
            && !(v.science || v.culture || v.religious || v.diplomatic)
            && crate::mirror::modeled_major_player_count(g) == 2
    }

    pub(in crate::ai::advanced) fn note_native_settler_shore(
        &mut self,
        g: &Game,
        pid: usize,
        uid: u32,
    ) {
        if !self.native_shore_profile(g, pid) {
            return;
        }
        self.native_settler_shore
            .retain(|id, _| g.units.contains_key(id));
        let unit = &g.units[&uid];
        if !g.is_embarked(unit) {
            if !self
                .native_settler_shore
                .get(&uid)
                .and_then(|watch| watch.landing)
                .is_some_and(|landing| landing.follows(g.turn, unit.pos))
            {
                self.native_settler_shore.remove(&uid);
            }
            return;
        }
        // The normal land deadline deliberately does not count water turns.
        // Read eligibility from the same opening clock, but sample coastal
        // positions before the emergency retreat and escort paths can return.
        self.note_settler_walk(g, pid, uid);
        self.native_settler_shore
            .entry(uid)
            .or_default()
            .see_water(g.turn, unit.pos);
    }

    /// Ulundi's t30 Settler spent t63–82 among six coastal plots. Its old
    /// deadline could not help while embarked. After a repeat in a bounded
    /// window, try an observed landfall that can itself hold a city. Do not
    /// pick an unpriced beach, skip a visible capture guard, or start a march
    /// across a different water body. Recheck before founding on host readback.
    pub(in crate::ai::advanced) fn native_settler_lands_after_coastal_loop(
        &mut self,
        g: &mut Game,
        pid: usize,
        uid: u32,
    ) -> bool {
        if !self.native_shore_profile(g, pid) {
            return false;
        }
        let Some(watch) = self.native_settler_shore.get(&uid) else {
            return false;
        };
        let Some(&(began, _, out)) = self.settler_walk_clock.get(&uid) else {
            return false;
        };
        let deadline = Self::settler_walk_deadline_turns(g);
        if began > Self::expansion_band_turn(g) || out < deadline {
            return false;
        }
        let cities = g.player_city_ids(pid);
        if cities.is_empty() || cities.len() > 3 {
            return false;
        }
        let unit = &g.units[&uid];
        let here = unit.pos;
        let afloat = g.is_embarked(unit);
        let continuing = watch
            .landing
            .filter(|landing| landing.follows(g.turn, here));
        if continuing.is_none() && !(afloat && watch.loops(g)) {
            return false;
        }
        let visible = self.battlefront_visibility(g, pid);
        let safe = |pos| {
            g.host_observed.contains(&pos)
                && g.sees(&visible, pos)
                && self.settlement_tile_risk(g, pid, Some(uid), pos, &visible)
                    <= SETTLER_STEP_RISK_LIMIT
        };
        let viable = |pos| {
            safe(pos)
                && g.map.get(pos).is_some_and(|tile| !g.rules.is_water(tile))
                && cities
                    .iter()
                    .any(|cid| g.wdist(g.cities[cid].pos, pos) <= LANDING_MAX_FROM_CITY)
        };
        let sites = match continuing {
            Some(landing) => vec![landing.site],
            None => g.wdisk(here, SHORE_SITE_RADIUS),
        };
        let best = self
            .settler_legal_among(
                g,
                pid,
                uid,
                sites.into_iter().filter(|&p| viable(p)).collect(),
            )
            .into_iter()
            .filter_map(|site| {
                let distance = g.wdist(here, site);
                if distance > SHORE_SITE_RADIUS {
                    return None;
                }
                let worth = self.settle_value(g, pid, site);
                if !worth.is_finite() || worth <= 0.0 {
                    return None;
                }
                if site == here {
                    return g.can_found_city(uid).then_some((site, site, worth, 0));
                }
                let step = g.route_step(uid, site, 0)?;
                if unit.moves_left <= 0.0
                    || !g.can_move(uid, step)
                    || !safe(step)
                    || g.wdist(step, site) >= distance
                {
                    return None;
                }
                // Once ashore the path may keep walking inland, but it may
                // not put the civilian back in the water to chase this site.
                if !afloat && g.map.get(step).is_some_and(|tile| g.rules.is_water(tile)) {
                    return None;
                }
                Some((site, step, worth, distance))
            })
            .max_by(|(a, _, va, da), (b, _, vb, db)| {
                (va - SETTLER_WALK_DEADLINE_STEP_MARGIN * f64::from(*da))
                    .total_cmp(&(vb - SETTLER_WALK_DEADLINE_STEP_MARGIN * f64::from(*db)))
                    .then_with(|| db.cmp(da))
                    .then_with(|| b.cmp(a))
            });
        let Some((site, next, worth, _)) = best else {
            return false;
        };
        if here == site {
            let founded = self.found_at_walk_deadline(g, pid, uid, out, deadline, worth);
            if founded {
                self.native_settler_shore.remove(&uid);
            }
            return founded;
        }
        if g.apply(
            pid,
            &Action::Move {
                unit: uid,
                to: next,
            },
        )
        .is_err()
        {
            return false;
        }
        self.native_settler_shore
            .get_mut(&uid)
            .expect("sampled")
            .landing = Some(Landfall {
            site,
            expected: next,
            issued: g.turn,
        });
        self.settler_targets.insert(uid, site);
        self.settler_relaxed_targets.insert(uid, site);
        self.settler_stalls.remove(&uid);
        self.settler_closest.remove(&uid);
        think!(self.journal(), Expansion, Decision, "Settler takes the local route to {site:?} instead of circling";
               "a repeated coastal route, a viable city site in reach, and a checked step at {next:?}"; site);
        true
    }
}

#[cfg(test)]
mod tests;
