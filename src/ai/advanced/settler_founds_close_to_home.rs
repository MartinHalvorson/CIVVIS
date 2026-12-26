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
//! before the flight, the shelter and the guard rules. One thing stops it: a
//! hostile soldier we can see beside the next tile. It then tries another tile
//! that is nearer to the site, and otherwise leaves the turn to the ordinary
//! routine.
//!
//! A site must be explored, legal, off the host's refused plots and another
//! Settler's site, no nearer to a rival's city than to ours, and able to hold
//! its Loyalty for [`STRANDED_SITE_MIN_HOLD_TURNS`] turns. Sites that the
//! cautious routine retired for this Settler are open to it again: most were
//! set aside for a raider that has moved on.
//!
//! With the gene off nothing changes.
//!
//! ## `near-home-walk-gives-up-a-stalled-site`
//!
//! **The finding.** A route is searched with the units on it ignored past
//! its first step (`Game::can_path_through_neighbor`), so a unit that never
//! leaves a tile two steps on sends the walk there, and from the tile before
//! it sends it back. The walk asked for the route's step alone and paced
//! between the two tiles with all its movement, turn after turn. In one
//! Science-shape Deity game (seed 946000000, seat 5) a Settler made 411 such
//! steps from turn 120 to the end at turn 186 and founded nothing, and the
//! seat trained no other Settler while it was out. Over 26 such games two
//! Settlers paced, for 162 of 3,064 Settler-turns.
//!
//! **The rule.** When the route's next step would undo the walk's own last
//! step, the tile the Settler stands on is a dead end for this site. The walk
//! remembers it, steps back out, and from then on asks for a route around
//! every dead end it knows. A route that leads onto a tile the walk left
//! earlier in the same turn marks a dead end too, and ends the turn's walk.
//!
//! A turn in which the walk takes no step because no route leads around its
//! dead ends is a turn turned back. After [`CLOSE_TO_HOME_STANDARD_TURNS`] of
//! them in a row the site is set aside for this Settler, for the ordinary
//! routine too for [`CLOSE_TO_HOME_SET_ASIDE_STANDARD_TURNS`], and the rule
//! takes its next best site in the same turn.
//!
//! Only the walk's own steps and the route's own answer count. A Settler the
//! routine brought back to shelter walks out the same way again, and one
//! that waits for a raider to leave waits where it stands and keeps its
//! site. Two earlier forms of this rule remembered every tile the Settler had
//! stood on and handed it to the ordinary routine for a time; over 26 maps
//! they took the site from 28 such Settlers, and four of those then sat 120
//! to 145 turns.
//!
//! With the gene off nothing changes.

use super::settler_never_idles::STRANDED_SITE_MIN_HOLD_TURNS;
use super::{AdvancedAi, SiteForecast};
use crate::game::{Action, Game};
use crate::think;
use crate::world::TileBits;
use crate::Pos;
use std::collections::BTreeSet;

/// What `near-home-walk-gives-up-a-stalled-site` remembers of one Settler.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct HomeWalk {
    /// The site the rest belongs to.
    site: Option<Pos>,
    /// The last step the walk itself took toward it: from, to.
    last_step: Option<(Pos, Pos)>,
    /// The tiles from which the route to it led back the way the walk came.
    dead_ends: BTreeSet<Pos>,
    /// The first of the turns in a row in which the walk took no step
    /// because no route led around those.
    turned_back_since: Option<u32>,
    /// The sites it gave up.
    given_up: BTreeSet<Pos>,
}

/// Standard turns the ordinary routine too leaves a site this rule set aside
/// for a Settler: long enough for a parked unit to have moved on.
pub(super) const CLOSE_TO_HOME_SET_ASIDE_STANDARD_TURNS: u32 = 24;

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
        let mut plots = BTreeSet::new();
        for cid in g.player_city_ids(pid) {
            plots.extend(g.wdisk(g.cities[&cid].pos, CLOSE_TO_HOME_RADIUS));
        }
        let given_up = self.settler_home_walks.get(&uid).map(|walk| &walk.given_up);
        plots
            .into_iter()
            .filter(|pos| g.players[pid].explored.contains(pos))
            .filter(|pos| given_up.is_none_or(|sites| !sites.contains(pos)))
            .filter(|pos| self.close_to_home_site_stands(g, pid, uid, *pos, visible))
            .map(|pos| {
                let walk = f64::from(g.wdist(here, pos)) * CLOSE_TO_HOME_WALK_PRICE;
                (pos, self.settle_value(g, pid, pos) - walk)
            })
            .max_by(|a, b| a.1.total_cmp(&b.1).then_with(|| b.0.cmp(&a.0)))
    }

    /// The route's next step to `site`, around the dead ends the walk knows.
    fn close_to_home_way(g: &Game, uid: u32, site: Pos, dead_ends: &BTreeSet<Pos>) -> Option<Pos> {
        if dead_ends.is_empty() {
            g.route_step(uid, site, 0)
        } else {
            g.route_step_avoiding_tiles(uid, site, dead_ends)
        }
    }

    /// The next tile of the walk: `way`, the route's, or another one nearer
    /// to the site when a hostile soldier stands beside that one. Never a
    /// dead end.
    fn close_to_home_next_tile(
        g: &Game,
        pid: usize,
        uid: u32,
        (site, way): (Pos, Option<Pos>),
        visible: &TileBits,
        dead_ends: &BTreeSet<Pos>,
    ) -> Option<Pos> {
        let at = g.units[&uid].pos;
        let open = |pos: &Pos| {
            !dead_ends.contains(pos)
                && g.can_move(uid, *pos)
                && !Self::raider_in_sight_beside(g, pid, *pos, visible)
        };
        way.filter(open).or_else(|| {
            let left = g.wdist(at, site);
            g.nbrs(at)
                .into_iter()
                .filter(|pos| g.wdist(*pos, site) < left)
                .filter(open)
                .min()
        })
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
        let patience = g.standard_duration(CLOSE_TO_HOME_STANDARD_TURNS).max(1);
        if g.turn.saturating_sub(began) < patience {
            return None;
        }
        let visible = self.battlefront_visibility(g, pid);
        let here = g.units[&uid].pos;
        let gives_up = self.near_home_walk_gives_up_a_stalled_site;
        if gives_up {
            self.settler_home_walks
                .retain(|other, _| g.units.contains_key(other));
            self.close_to_home_walk_gives_up(g, uid, patience);
        }
        let given_up = |site: &Pos| {
            let walk = self.settler_home_walks.get(&uid);
            walk.is_some_and(|walk| walk.given_up.contains(site))
        };
        let named = self.settler_targets.get(&uid).copied();
        let kept = self
            .settler_home_sites
            .get(&uid)
            .copied()
            .or(named.filter(|site| g.wdist(here, *site) <= CLOSE_TO_HOME_KEEPS_ITS_SITE))
            .filter(|site| !given_up(site))
            .filter(|site| self.close_to_home_site_stands(g, pid, uid, *site, &visible));
        let site = match kept {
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
        if gives_up {
            let walk = self.settler_home_walks.entry(uid).or_default();
            if walk.site != Some(site) {
                walk.site = Some(site);
                walk.last_step = None;
                walk.dead_ends.clear();
                walk.turned_back_since = None;
            }
        }
        // The tiles this turn's walk has left, and whether it ended for want
        // of a route around its dead ends.
        let (mut left, mut turned_back) = (BTreeSet::new(), false);
        let no_dead_ends = BTreeSet::new();
        let mut walked = false;
        for _ in 0..STEPS_IN_A_TURN {
            let Some(at) = g.units.get(&uid).map(|unit| unit.pos) else {
                return Some(true);
            };
            if at == site {
                return (self.founds_close_to_home(g, pid, uid, site) || walked).then_some(true);
            }
            let visible = self.battlefront_visibility(g, pid);
            let walk = self.settler_home_walks.get(&uid);
            let dead_ends = walk.map_or(&no_dead_ends, |walk| &walk.dead_ends);
            let last_step = walk.and_then(|walk| walk.last_step);
            let way = Self::close_to_home_way(g, uid, site, dead_ends);
            let next = Self::close_to_home_next_tile(g, pid, uid, (site, way), &visible, dead_ends);
            let Some(to) = next else {
                turned_back = way.is_none() && !dead_ends.is_empty();
                break;
            };
            let undoes = last_step == Some((to, at));
            if gives_up && (undoes || left.contains(&to)) {
                if way != Some(to) {
                    // Only the detour around a raider leads back: wait here.
                    break;
                }
                // The route itself leads back the way the walk came: a dead
                // end. Out of it by the one step that undoes the last, and
                // no farther back than that.
                let walk = self.settler_home_walks.entry(uid).or_default();
                walk.dead_ends.insert(at);
                if !undoes {
                    break;
                }
            }
            if g.apply(pid, &Action::Move { unit: uid, to }).is_err() {
                break;
            }
            if let Some(walk) = self.settler_home_walks.get_mut(&uid) {
                walk.last_step = Some((at, to));
                left.insert(at);
            }
            walked = true;
        }
        if let Some(walk) = self.settler_home_walks.get_mut(&uid) {
            if walked || !turned_back {
                walk.turned_back_since = None;
            } else if walk.turned_back_since.is_none() {
                walk.turned_back_since = Some(g.turn);
            }
        }
        walked.then_some(true)
    }

    /// `near-home-walk-gives-up-a-stalled-site`: sets the Settler's site aside
    /// once its walk has been turned back for `patience` turns in a row.
    fn close_to_home_walk_gives_up(&mut self, g: &Game, uid: u32, patience: u32) {
        let Some(walk) = self.settler_home_walks.get_mut(&uid) else {
            return;
        };
        let held = self.settler_home_sites.get(&uid).copied();
        let (Some(since), Some(site)) = (walk.turned_back_since, held) else {
            return;
        };
        let turns = g.turn.saturating_sub(since);
        if walk.site != Some(site) || turns < patience {
            return;
        }
        let rest = g.standard_duration(CLOSE_TO_HOME_SET_ASIDE_STANDARD_TURNS);
        let until = g.turn + rest.max(1);
        walk.site = None;
        walk.last_step = None;
        walk.dead_ends.clear();
        walk.turned_back_since = None;
        walk.given_up.insert(site);
        self.settler_home_sites.remove(&uid);
        if self.settler_targets.get(&uid) == Some(&site) {
            self.settler_targets.remove(&uid);
            self.settler_relaxed_targets.remove(&uid);
        }
        let dead = self.settler_dead_sites.entry(uid).or_default();
        dead.insert(site, until);
        think!(self.journal(), Expansion, Decision,
               "Settler gives up its walk to {site:?} close to home";
               "near-home-walk-gives-up-a-stalled-site: turned back {turns} turns in a row, no \
                route leads around the dead ends it met; the site is set aside until turn \
                {until} and the rule takes its next one; settler {uid}"; site);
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
