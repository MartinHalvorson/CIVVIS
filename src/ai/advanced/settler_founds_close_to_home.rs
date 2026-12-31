//! `settler-founds-close-to-home`: a Settler that has been out for three
//! Online turns goes straight to the best known site near our cities.
//!
//! **The finding.** Ten filmed Hot Seat games against RHAI v5.2 (2026-12-24
//! to 26, three CIVVIS seats a table) trained 314 Settlers. 293 founded and
//! only 11 were lost, but the seats that ended weakest founded 6 or 7 cities
//! and their Settlers walked 16 to 22 turns. Game 9's seat 0 held three cities
//! from turn 50 to 80 with 17 to 32 legal sites within five tiles of them, and
//! Game 8's seat 1 three or four cities from turn 50 to 120 with 7 to 23. A
//! site stood two to five tiles away and the walk was turned back each turn by
//! another caution: the flight from a raider's reach, the safe step that
//! refuses every neighbour, the wait for a guard, the war shelter, a naval
//! escort for one tile of water.
//!
//! In the simulator, planting every waiting Settler at once is worth a city
//! and 7% of a seat's output at turn 100, and sites within five tiles of our
//! cities are worth as much as sites farther out.
//!
//! **The rule.** From [`CLOSE_TO_HOME_STANDARD_TURNS`] after its first turn a
//! Settler takes the best site within [`CLOSE_TO_HOME_RADIUS`] tiles of a city
//! of ours, each tile of the walk charged [`CLOSE_TO_HOME_WALK_PRICE`], keeps
//! it, walks there with all its movement and founds on arrival. This comes
//! before the flight, the shelter and the guard rules. A visible hostile
//! soldier beside the next tile diverts the walk to another tile nearer to
//! the site, or leaves the turn to the ordinary routine. A live Settler
//! returning to a known route also checks its stop for the night when its
//! war shelter and capture lessons are in effect.
//!
//! A site must be explored, legal, off the host's refused plots and another
//! Settler's site, no nearer to a rival's city than to ours, and able to hold
//! its Loyalty for [`STRANDED_SITE_MIN_HOLD_TURNS`] turns. Sites that the
//! cautious routine retired for this Settler are open to it again: most were
//! set aside for a raider that has moved on.
//!
//! With the gene off nothing changes.
//!
//! ## `near-home-walk-keeps-out-of-reach`
//!
//! The walk stops for a soldier *beside* the next tile, and a raider takes a
//! Settler from two tiles off or more. Paired on 77 whole Deity games against
//! the RHAI v5 field (2026-12-26, the first block of the rule's screen) the
//! seat lost 0.44 Settlers a game to barbarians with the rule and 0.22
//! without it (z 2.6), where the rule halved the Settlers a rival took (0.25
//! against 0.49) and founded as many cities.
//!
//! Under this second gene the walk takes no step onto a tile a raider in
//! sight could take next turn ([`AdvancedAi::barbarian_reach`], the reach the
//! cautious routine reads). Two things are left open: a tile a city or the
//! Settler's own guard holds, and the site itself when the Settler arrives
//! with movement left and so founds before the raider moves. A walk with no
//! open tile nearer to the site goes to the cautious routine, which calls a
//! guard or steps back. Off, the walk is as it merged.
//!
//! ## `settler-turns-home-at-once`
//!
//! Under this third gene the walk starts on the Settler's first turn and not
//! after three: what those turns buy is a longer walk. 600 simulated games of
//! six seats at Prince with Deity barbarians (2026-12-26), every second seat
//! of a game under the gene: 0.23 more cities at turn 75 (z 5.2) and 0.25 at
//! turn 100 (z 4.8), 0.47 points more of the table's score (z 3.6), and the
//! winner of 323 games against 277 (z 1.9). Barbarians took 0.97 Settlers a
//! seat against 0.64. A live Civilization VI seat keeps the three turns until
//! a screen on that field says otherwise.

use super::civilian_safety::{BarbarianReach, REACH_SCAN_RADIUS};
use super::settler_never_idles::STRANDED_SITE_MIN_HOLD_TURNS;
use super::{AdvancedAi, SiteForecast, STACKED_GUARD_MIN_HP};
use crate::game::{Action, Game};
use crate::think;
use crate::world::TileBits;
use crate::Pos;

/// Standard turns after its first one before a Settler turns to the sites
/// near home: three on Online speed.
pub(super) const CLOSE_TO_HOME_STANDARD_TURNS: u32 = 6;

/// How far from a city of ours the rule looks for a site.
pub(super) const CLOSE_TO_HOME_RADIUS: i32 = 5;

/// What a tile of the walk takes off a site's worth. The ordinary search
/// charges 1.25, against sites that differ by tens of points.
pub(super) const CLOSE_TO_HOME_WALK_PRICE: f64 = 4.0;

/// A Settler this near to the site it already walks to keeps that one.
pub(super) const CLOSE_TO_HOME_KEEPS_ITS_SITE: i32 = 3;

/// Steps in one turn at the most: a bound for the loop, not a rule.
const STEPS_IN_A_TURN: usize = 6;

impl AdvancedAi {
    /// Whether a hostile soldier this seat can see stands beside `pos` or on it.
    fn raider_in_sight_beside(g: &Game, pid: usize, pos: Pos, visible: &TileBits) -> bool {
        g.wdisk(pos, 1).into_iter().any(|at| {
            g.sees(visible, at)
                && g.unit_ids_at(at).iter().any(|uid| {
                    let unit = &g.units[uid];
                    g.is_at_war(pid, unit.owner)
                        && g.rules.units[unit.kind].class == "military"
                        && g.unit_visible_to(*uid, pid)
                })
        })
    }

    /// Whether the Settler may walk to `site` and found there under this rule.
    fn close_to_home_site_stands(
        &self,
        g: &Game,
        pid: usize,
        uid: u32,
        site: Pos,
        visible: &TileBits,
    ) -> bool {
        self.base.valid_settle_site(g, pid, site)
            && !Self::plot_is_unseen(g, site)
            && !g.blocked_city_sites.contains(&site)
            && !self.settler_target_reserved_by_other(g, pid, uid, site)
            && !self.named_site_spaced_out(g, pid, uid, site)
            && !Self::inside_rival_sphere(g, pid, site)
            && !Self::raider_in_sight_beside(g, pid, site, visible)
            && (g.units[&uid].pos == site || g.route_step(uid, site, 0).is_some())
            && self
                .unheld_site_revolt(g, pid, site, &SiteForecast::new())
                .is_none_or(|(_, turns)| turns >= STRANDED_SITE_MIN_HOLD_TURNS)
    }

    /// The best site near our cities and its worth, net of the walk.
    pub(super) fn close_to_home_site(
        &self,
        g: &Game,
        pid: usize,
        uid: u32,
        visible: &TileBits,
    ) -> Option<(Pos, f64)> {
        let here = g.units[&uid].pos;
        let cities = g.player_city_ids(pid);
        let homes = || cities.iter().map(|cid| g.cities[cid].pos);
        // Most plots this near are too near one of our cities to found on.
        // They count as seen, as a plot does once a city has named it.
        let mut seen = TileBits::with_capacity(g.map.tiles.len());
        let spacing = g.founding_spacing(self.base.w.min_city_dist);
        for home in homes() {
            g.for_each_excluded_site(&spacing, home, |index| seen.insert(index));
        }
        let mut plots = Vec::new();
        for home in homes() {
            for pos in g.wdisk(home, CLOSE_TO_HOME_RADIUS) {
                let index = g.map.tiles.index_of(pos);
                if let Some(index) = index.filter(|index| !seen.contains(*index)) {
                    seen.insert(index);
                    plots.push(pos);
                }
            }
        }
        plots
            .into_iter()
            .filter(|pos| g.players[pid].explored.contains(pos))
            .filter(|pos| self.close_to_home_site_stands(g, pid, uid, *pos, visible))
            .map(|pos| {
                let walk = f64::from(g.wdist(here, pos)) * CLOSE_TO_HOME_WALK_PRICE;
                (pos, self.settle_value(g, pid, pos) - walk)
            })
            .max_by(|a, b| a.1.total_cmp(&b.1).then_with(|| b.0.cmp(&a.0)))
    }

    /// `near-home-walk-keeps-out-of-reach`: whether the walk may step from
    /// `at` to `to`. No raider in sight can take the tile next turn, or a city
    /// or the Settler's guard holds it, or it is the site and the Settler
    /// arrives with the movement to found.
    fn close_to_home_step_keeps_out_of_reach(
        &self,
        g: &Game,
        pid: usize,
        uid: u32,
        (at, to, site): (Pos, Pos, Pos),
        reach: &BarbarianReach,
    ) -> bool {
        self.civilian_safe_at(g, pid, uid, to, reach)
            || (to == site && g.units[&uid].moves_left - g.step_cost_for(uid, at, to) > 1e-9)
    }

    /// The next tile of the walk: the route's, or another one nearer to the
    /// site when a hostile soldier stands beside that one or `allowed`
    /// refuses it.
    fn close_to_home_next_tile(
        g: &Game,
        pid: usize,
        uid: u32,
        site: Pos,
        visible: &TileBits,
        allowed: impl Fn(Pos) -> bool,
    ) -> Option<Pos> {
        let at = g.units[&uid].pos;
        let open = |pos: &Pos| {
            g.can_move(uid, *pos)
                && !Self::raider_in_sight_beside(g, pid, *pos, visible)
                && allowed(*pos)
        };
        g.route_step(uid, site, 0).filter(open).or_else(|| {
            let left = g.wdist(at, site);
            g.nbrs(at)
                .into_iter()
                .filter(|pos| g.wdist(*pos, site) < left)
                .filter(open)
                .min()
        })
    }

    /// Let the ordinary shelter routine check the walk before a Settler
    /// doubles back or spends its last movement in reach of an enemy.
    pub(super) fn home_walk_needs_shelter(
        &self,
        g: &Game,
        pid: usize,
        uid: u32,
        site: Pos,
    ) -> bool {
        let unit = &g.units[&uid];
        let here = unit.pos;
        if !self.settler_founds_close_to_home
            || !self.settler_shelters_from_the_war_3
            || !g.host_observed.contains(&here)
            || self.settler_home_sites.get(&uid) != Some(&site)
            || self.settler_targets.get(&uid) != Some(&site)
            || here == site
            || !g.at_war_with_a_major(pid)
        {
            return false;
        }
        let Some(walk) = g.route_preview(uid, site) else {
            return false;
        };
        let [(step, 0), rest @ ..] = walk.as_slice() else {
            return false;
        };
        // After shelter takes the first step, do not let this same walk
        // immediately undo it on the next pass through the unit planner.
        let undo = self.base.revisits_this_turn(g.turn, uid, *step, false);
        let exposed = g.city_at(here).is_none()
            && matches!(rest, [(_, later), ..] if *later > 0)
            && unit.moves_left > g.step_cost_for(uid, here, *step);
        let reversal = g.wdist(here, site) > 1 && (undo || exposed);

        // Series 5 Game 9, turn 86. One Settler spent both steps leaving
        // Paris. Another reached its site but could not found that turn.
        // Check the stop when leaving a city or reaching the site.
        // A Settler already in the field can still make progress.
        let mut stop = here;
        let mut left = unit.moves_left;
        for &(next, turn) in &walk {
            if turn != 0 {
                break;
            }
            left -= g.step_cost_for(uid, stop, next);
            stop = next;
        }
        let risks_capture = self.live_settler_capture_lessons
            && (stop == site || g.city_at(here).is_some_and(|id| g.cities[&id].owner == pid))
            && (stop != site || left <= 1e-9)
            && !self.civilian_safe_at(
                g,
                pid,
                uid,
                stop,
                &self.barbarian_reach(g, pid, here, REACH_SCAN_RADIUS),
            );
        // A soldier who can only reach a later part of the route does
        // not confirm a past sighting near today's stop.
        let threatened = if reversal {
            site
        } else if risks_capture {
            // A bound land escort can leave with the Settler. A soldier
            // that has already spent its movement in town cannot.
            if self.settler_guard_holds_on()
                && self
                    .settler_guards
                    .get(&uid)
                    .and_then(|id| g.units.get(id))
                    .is_some_and(|guard| guard.pos == here && guard.hp >= STACKED_GUARD_MIN_HP)
                && g.map.get(stop).is_some_and(|tile| !g.rules.is_water(tile))
                && self.guard_can_follow(g, pid, uid, here, stop)
            {
                return false;
            }
            stop
        } else {
            return false;
        };
        matches!(
            self.war_soldier_reaching_the_walk(g, pid, uid, threatened),
            Some(Some(_))
        )
    }

    /// `settler-founds-close-to-home`: `Some(true)` when the Settler founded or
    /// walked, `None` to leave its turn to the ordinary routine.
    pub(super) fn settler_founds_close_to_home_step(
        &mut self,
        g: &mut Game,
        pid: usize,
        uid: u32,
    ) -> Option<bool> {
        if !self.settler_founds_close_to_home || g.player_city_ids(pid).is_empty() {
            return None;
        }
        self.settler_home_sites
            .retain(|other, _| g.units.contains_key(other));
        let (began, _) = self.note_settler_walk(g, pid, uid);
        let at_once = self.settler_turns_home_at_once && !self.plays_as_a_live_seat(g, pid);
        let patience = match at_once {
            true => 0,
            false => g.standard_duration(CLOSE_TO_HOME_STANDARD_TURNS).max(1),
        };
        if g.turn.saturating_sub(began) < patience {
            return None;
        }
        let visible = self.battlefront_visibility(g, pid);
        let here = g.units[&uid].pos;
        let named = self.settler_targets.get(&uid).copied();
        let kept = self
            .settler_home_sites
            .get(&uid)
            .copied()
            .or(named.filter(|site| g.wdist(here, *site) <= CLOSE_TO_HOME_KEEPS_ITS_SITE))
            .filter(|site| self.close_to_home_site_stands(g, pid, uid, *site, &visible));
        let site = match kept {
            Some(site) if self.home_walk_needs_shelter(g, pid, uid, site) => {
                think!(self.journal(), Expansion, Detail,
                       "Settler checks shelter before stepping toward {site:?}";
                       "settler-founds-close-to-home: a visible soldier can reach the walk and the Settler risks capture or a return step"; here);
                return None;
            }
            Some(site) => site,
            None => {
                self.settler_home_sites.remove(&uid);
                let (site, worth) = self.close_to_home_site(g, pid, uid, &visible)?;
                think!(self.journal(), Expansion, Detail,
                       "Settler turns to {site:?} close to home";
                       "settler-founds-close-to-home: {} turns since it set out; the site is {} \
                        tiles away and worth {worth:.1} net of the walk",
                       g.turn - began, g.wdist(here, site); site);
                site
            }
        };
        self.settler_home_sites.insert(uid, site);
        self.settler_targets.insert(uid, site);
        self.settler_relaxed_targets.insert(uid, site);
        self.settler_stalls.remove(&uid);
        self.settler_closest.remove(&uid);
        let mut walked = false;
        for _ in 0..STEPS_IN_A_TURN {
            let Some(at) = g.units.get(&uid).map(|unit| unit.pos) else {
                return Some(true);
            };
            if at == site {
                return (self.founds_close_to_home(g, pid, uid, site) || walked).then_some(true);
            }
            let visible = self.battlefront_visibility(g, pid);
            let reach = self
                .near_home_walk_keeps_out_of_reach
                .then(|| self.barbarian_reach(g, pid, at, REACH_SCAN_RADIUS));
            let allowed = |to: Pos| {
                reach.as_ref().is_none_or(|reach| {
                    self.close_to_home_step_keeps_out_of_reach(g, pid, uid, (at, to, site), reach)
                })
            };
            let Some(to) = Self::close_to_home_next_tile(g, pid, uid, site, &visible, allowed)
            else {
                let in_reach = reach.is_some()
                    && Self::close_to_home_next_tile(g, pid, uid, site, &visible, |_| true)
                        .is_some();
                if in_reach {
                    think!(self.journal(), Expansion, Detail,
                           "Settler stops its walk home short of a raider's reach";
                           "near-home-walk-keeps-out-of-reach: every tile nearer to {site:?} \
                            could be taken next turn"; at);
                }
                break;
            };
            if g.apply(pid, &Action::Move { unit: uid, to }).is_err() {
                break;
            }
            // The regular search can reject this site on the very next pass and walk
            // straight back (Series 5 Game 6, Georgia). Give its reversal check the
            // step we took here. Leave other routes and wartime retreats open.
            if g.host_observed.contains(&at)
                && g.barb_pid.is_none()
                && self
                    .settler_dead_sites
                    .get(&uid)
                    .is_some_and(|sites| sites.contains_key(&site))
                && !g.at_war_with_a_major(pid)
            {
                self.base.record_path_step(g, uid, at);
            }
            walked = true;
        }
        walked.then_some(true)
    }

    fn founds_close_to_home(&mut self, g: &mut Game, pid: usize, uid: u32, site: Pos) -> bool {
        let worth = self.settle_value(g, pid, site);
        let founded =
            g.can_found_city(uid) && g.apply(pid, &Action::FoundCity { unit: uid }).is_ok();
        if founded {
            self.settler_home_sites.remove(&uid);
            self.settler_targets.remove(&uid);
            self.settler_relaxed_targets.remove(&uid);
            think!(self.journal(), Expansion, Decision, "Founding a city at {site:?}";
                   "settler-founds-close-to-home: the site is worth {worth:.1}; the empire now \
                    holds {} cities", g.player_city_ids(pid).len(); site);
        }
        founded
    }
}

#[cfg(test)]
mod tests;
