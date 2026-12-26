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
//! ## `near-home-walk-keeps-its-settler`
//!
//! **The finding.** A Settler's turn can be asked for more than once, and on
//! a turn the walk has no step it goes to the ordinary routine. That routine
//! judges the walk's site by its own checks (the step's risk, the Settler
//! lens, the sites it retired for this Settler), sets it aside, names
//! another and marches there. On the next turn this rule names its own site
//! again. In 26 Science-shape Deity games of 2026-12-26 (seeds 946000000 to
//! 946000025) 131 of 253 Settlers changed destination 450 times; 33 of them,
//! in 20 games, four times or more, over 766 turns between their first and
//! last change. One (seed 946000022, Settler 354) stepped west for this rule
//! and back east for the routine every turn from turn 82, and founded on
//! turn 109, three tiles from where it had stood.
//!
//! **The rule.** On a turn the walk ran for a Settler and it does not stand
//! on its site, the ordinary routine names it no other site. The flight and
//! the shelter come first, as before; after them the Settler waits. When the
//! walk has gone [`CLOSE_TO_HOME_STANDARD_TURNS`] in a row without a step,
//! its site is set aside for this Settler for
//! [`CLOSE_TO_HOME_IDLE_SITE_STANDARD_TURNS`] and the rule takes its next
//! best. With no site left the Settler is the ordinary routine's again.
//!
//! With the gene off nothing changes.

use super::settler_never_idles::STRANDED_SITE_MIN_HOLD_TURNS;
use super::{AdvancedAi, SiteForecast};
use crate::game::{Action, Game};
use crate::think;
use crate::world::TileBits;
use crate::Pos;
use std::collections::{BTreeMap, BTreeSet};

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

/// What `near-home-walk-keeps-its-settler` remembers of one Settler.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct HomeHold {
    /// The turn the walk last ran for it.
    asked_on: Option<u32>,
    /// The turn the walk last took a step.
    stepped_on: Option<u32>,
    /// The first of the turns in a row on which the walk took no step.
    idle_since: Option<u32>,
    /// The sites set aside for it, and the turn each is open again.
    set_aside: BTreeMap<Pos, u32>,
}

/// Standard turns a site stays set aside for a Settler whose walk made no
/// step toward it: long enough for what stood in the way to have moved on.
pub(super) const CLOSE_TO_HOME_IDLE_SITE_STANDARD_TURNS: u32 = 24;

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
        let hold = self.settler_home_holds.get(&uid);
        !hold.is_some_and(|hold| hold.set_aside.contains_key(&site))
            && self.base.valid_settle_site(g, pid, site)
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

    /// The next tile of the walk: the route's, or another one nearer to the
    /// site when a hostile soldier stands beside that one.
    fn close_to_home_next_tile(
        g: &Game,
        pid: usize,
        uid: u32,
        site: Pos,
        visible: &TileBits,
    ) -> Option<Pos> {
        let at = g.units[&uid].pos;
        let open = |pos: &Pos| {
            g.can_move(uid, *pos) && !Self::raider_in_sight_beside(g, pid, *pos, visible)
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
        let keeps = self.near_home_walk_keeps_its_settler;
        if keeps {
            self.settler_home_holds
                .retain(|other, _| g.units.contains_key(other));
            self.close_to_home_hold_gives_up(g, uid, patience);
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
                if let Some(hold) = self.settler_home_holds.get_mut(&uid) {
                    hold.idle_since = None;
                }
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
        if keeps {
            let hold = self.settler_home_holds.entry(uid).or_default();
            hold.asked_on = Some(g.turn);
        }
        let mut walked = false;
        for _ in 0..STEPS_IN_A_TURN {
            let Some(at) = g.units.get(&uid).map(|unit| unit.pos) else {
                return Some(true);
            };
            if at == site {
                let done = self.founds_close_to_home(g, pid, uid, site) || walked;
                self.note_close_to_home_step(g, uid, done);
                return done.then_some(true);
            }
            let visible = self.battlefront_visibility(g, pid);
            let Some(to) = Self::close_to_home_next_tile(g, pid, uid, site, &visible) else {
                break;
            };
            if g.apply(pid, &Action::Move { unit: uid, to }).is_err() {
                break;
            }
            walked = true;
        }
        self.note_close_to_home_step(g, uid, walked);
        walked.then_some(true)
    }

    /// `near-home-walk-keeps-its-settler`: counts the turns in a row on which
    /// the walk took no step. A turn it stepped on is no such turn, however
    /// often the Settler's turn is asked for after the step.
    fn note_close_to_home_step(&mut self, g: &Game, uid: u32, stepped: bool) {
        let Some(hold) = self.settler_home_holds.get_mut(&uid) else {
            return;
        };
        if stepped {
            hold.stepped_on = Some(g.turn);
            hold.idle_since = None;
        } else if hold.stepped_on != Some(g.turn) && hold.idle_since.is_none() {
            hold.idle_since = Some(g.turn);
        }
    }

    /// `near-home-walk-keeps-its-settler`: sets the Settler's site aside once
    /// its walk has gone `patience` turns in a row without a step.
    fn close_to_home_hold_gives_up(&mut self, g: &Game, uid: u32, patience: u32) {
        let Some(hold) = self.settler_home_holds.get_mut(&uid) else {
            return;
        };
        hold.set_aside.retain(|_, until| *until > g.turn);
        let held = self.settler_home_sites.get(&uid).copied();
        let (Some(since), Some(site)) = (hold.idle_since, held) else {
            return;
        };
        let turns = g.turn.saturating_sub(since);
        if turns < patience {
            return;
        }
        let rest = g.standard_duration(CLOSE_TO_HOME_IDLE_SITE_STANDARD_TURNS);
        let until = g.turn + rest.max(1);
        hold.idle_since = None;
        hold.set_aside.insert(site, until);
        self.settler_home_sites.remove(&uid);
        if self.settler_targets.get(&uid) == Some(&site) {
            self.settler_targets.remove(&uid);
            self.settler_relaxed_targets.remove(&uid);
        }
        think!(self.journal(), Expansion, Decision,
               "Settler sets aside its site {site:?} close to home";
               "near-home-walk-keeps-its-settler: {turns} turns in a row without a step \
                toward it; the rule takes its next best site, and this one is open again on \
                turn {until}; settler {uid}"; site);
    }

    /// `near-home-walk-keeps-its-settler`: whether the ordinary routine leaves
    /// this Settler where it stands. It does on a turn the walk ran for it,
    /// unless the Settler stands on its site: the flight and the shelter have
    /// had their say by then, and no other rule names it a site.
    pub(super) fn near_home_walk_keeps_the_settler(&self, g: &Game, uid: u32) -> bool {
        if !self.near_home_walk_keeps_its_settler {
            return false;
        }
        let hold = self.settler_home_holds.get(&uid);
        let asked = hold.and_then(|hold| hold.asked_on);
        let site = self.settler_home_sites.get(&uid).copied();
        let here = g.units.get(&uid).map(|unit| unit.pos);
        let (Some(site), Some(here)) = (site, here) else {
            return false;
        };
        if asked != Some(g.turn) || here == site {
            return false;
        }
        think!(self.journal(), Expansion, Detail,
               "Settler waits for its walk to {site:?} close to home";
               "near-home-walk-keeps-its-settler: the walk has no step now; the ordinary \
                routine names no other site for it"; site);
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
