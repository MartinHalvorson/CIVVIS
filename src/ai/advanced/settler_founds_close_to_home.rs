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
//! ## `near-home-walk-brings-its-guard`
//!
//! **The finding.** The walk moves the Settler and nothing else, and a
//! Settler's turn comes before its guard's. So a Settler that starts its turn
//! with its guard on its tile walks out from under it, and stands alone until
//! the guard has caught up. Traced on Deity seed 946000019 (2026-12-26,
//! Settler 1282, guard Musketman 551, site (15, 37)): on turns 107 to 109 the
//! guard stood on the Settler's tile with both its moves, the walk stepped the
//! Settler one tile on, and the ordinary routine stepped it back to the guard.
//! On turn 110 the walk took it two tiles onto the site with no movement left
//! to found, the guard stayed behind, and barbarians took the Settler before
//! its next turn. A unit that shares its tile with a soldier cannot be taken.
//!
//! **The rule.** Before each step of the walk, the Settler's guard steps to
//! the same tile first when it stands on the Settler's tile and can make the
//! step. The guard is the one the escort rules bound to this Settler, never
//! another soldier that happens to stand there. When the guard cannot come
//! the walk is as it merged.
//!
//! With the gene off nothing changes.
//!
//! **The two together.** The out-of-reach test runs before the guard has
//! moved, so on its own reading a tile a raider could take is closed even
//! when the guard is about to stand on it. With both genes on, a tile the
//! guard at hand steps to first counts as open when that guard would hold
//! it: healthy, and not outmatched by a hostile in sight, the measure the
//! cautious routine holds a stacked guard to. If the guard's step then
//! fails, the Settler does not take a step that was open only for it.

use super::civilian_safety::{BarbarianReach, REACH_SCAN_RADIUS};
use super::settler_never_idles::STRANDED_SITE_MIN_HOLD_TURNS;
use super::{AdvancedAi, SiteForecast, STACKED_GUARD_MIN_HP};
use crate::game::{Action, Game};
use crate::think;
use crate::world::TileBits;
use crate::Pos;
use std::collections::BTreeSet;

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
    /// arrives with the movement to found. Under
    /// `near-home-walk-brings-its-guard` as well, a tile the guard steps to
    /// first and can hold is open too.
    fn close_to_home_step_keeps_out_of_reach(
        &self,
        g: &Game,
        pid: usize,
        uid: u32,
        (at, to, site): (Pos, Pos, Pos),
        reach: &BarbarianReach,
    ) -> bool {
        self.close_to_home_step_is_open_alone(g, pid, uid, (at, to, site), reach)
            || self.close_to_home_guard_holds_the_step(g, pid, uid, (at, to))
    }

    /// The part of the test above that asks nothing of the guard's step.
    fn close_to_home_step_is_open_alone(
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

    /// `near-home-walk-brings-its-guard`: the guard bound to this Settler,
    /// when it stands on the Settler's tile `at` and can step to `to`.
    fn close_to_home_guard_at_hand(
        &self,
        g: &Game,
        pid: usize,
        uid: u32,
        (at, to): (Pos, Pos),
    ) -> Option<u32> {
        if !self.near_home_walk_brings_its_guard {
            return None;
        }
        let guard = self.settler_guards.get(&uid).copied()?;
        let stands_here = g
            .units
            .get(&guard)
            .is_some_and(|unit| unit.owner == pid && unit.pos == at && unit.moves_left > 0.0);
        (stands_here && g.can_move(guard, to)).then_some(guard)
    }

    /// The two walk genes together: the guard at hand would hold `to` for the
    /// Settler, by the measure the cautious routine holds a stacked guard to
    /// (healthy, and not outmatched by a hostile in sight).
    fn close_to_home_guard_holds_the_step(
        &self,
        g: &Game,
        pid: usize,
        uid: u32,
        (at, to): (Pos, Pos),
    ) -> bool {
        self.close_to_home_guard_at_hand(g, pid, uid, (at, to))
            .and_then(|guard| g.units.get(&guard))
            .is_some_and(|unit| {
                !self.settler_guard_holds_on()
                    || (unit.hp >= STACKED_GUARD_MIN_HP
                        && !self.guard_outmatched_at(
                            g,
                            pid,
                            unit,
                            to,
                            &self.battlefront_visibility(g, pid),
                        ))
            })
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
        let named = self.settler_targets.get(&uid).copied();
        let kept = self
            .settler_home_sites
            .get(&uid)
            .copied()
            .or(named.filter(|site| g.wdist(here, *site) <= CLOSE_TO_HOME_KEEPS_ITS_SITE))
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
            let needs_its_guard = reach.as_ref().is_some_and(|reach| {
                !self.close_to_home_step_is_open_alone(g, pid, uid, (at, to, site), reach)
            });
            let guarded = self.close_to_home_guard_steps_first(g, pid, uid, (at, to));
            if needs_its_guard && !guarded {
                break;
            }
            if g.apply(pid, &Action::Move { unit: uid, to }).is_err() {
                break;
            }
            walked = true;
        }
        walked.then_some(true)
    }

    /// `near-home-walk-brings-its-guard`: the Settler's bound guard, standing
    /// on the Settler's tile `at`, steps to `to` ahead of it. Whether it did.
    fn close_to_home_guard_steps_first(
        &self,
        g: &mut Game,
        pid: usize,
        uid: u32,
        (at, to): (Pos, Pos),
    ) -> bool {
        let Some(guard) = self.close_to_home_guard_at_hand(g, pid, uid, (at, to)) else {
            return false;
        };
        if g.apply(pid, &Action::Move { unit: guard, to }).is_err() {
            return false;
        }
        think!(self.journal(), Expansion, Detail,
               "Guard steps ahead of its Settler";
               "near-home-walk-brings-its-guard: the Settler walks to its site close to home, \
                and a unit that shares its tile with a soldier cannot be taken; settler {uid}";
               to);
        true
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
