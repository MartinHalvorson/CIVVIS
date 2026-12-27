//! `overdue-settler-founds-what-it-reaches`: a Settler half again past its
//! walk deadline holds one legal site within four tiles and founds there.
//! `overdue-clock-counts-the-held-turns` runs the same step on a clock of
//! every game turn since the walk began. See the module notes on
//! `advanced/settler_walk_deadline.rs`.

use super::super::AdvancedAi;
use super::SETTLER_WALK_DEADLINE_STEP_MARGIN;
use crate::game::{Action, Game};
use crate::think;
use crate::Pos;

/// How far the overdue Settler looks: four tiles, two turns of a Settler's
/// walk on open ground, the reach `stalled-settler-takes-a-safe-site` uses.
pub const OVERDUE_SETTLER_RADIUS: i32 = 4;

/// Standard turns the overdue Settler holds one site before it is set aside
/// for this Settler and another is picked: ten turns on Online speed.
#[allow(non_snake_case)]
#[inline(always)]
pub fn OVERDUE_SETTLER_HOLD_STANDARD() -> u32 { crate::ai::knobs::u(1155, 15) }

impl AdvancedAi {
    /// Turns out of a city past which a walk is overdue: the deadline and
    /// half again (24 on Online speed, against a deadline of 16).
    pub(in crate::ai::advanced) fn overdue_settler_turns(g: &Game) -> u32 {
        let deadline = Self::settler_walk_deadline_turns(g);
        deadline + deadline.div_ceil(2)
    }

    /// The turns the overdue clock reads for a walk that began on `began`
    /// and has spent `out` turns out of a city on land. Under
    /// `overdue-clock-counts-the-held-turns` every game turn since the walk
    /// began counts: the turns sheltering in a city, waiting afloat for a
    /// naval guard or held at home for an escort are turns the empire went
    /// without the city all the same. Off, the turns out on land.
    pub(in crate::ai::advanced) fn overdue_settler_clock(
        &self,
        g: &Game,
        began: u32,
        out: u32,
    ) -> u32 {
        if self.overdue_clock_counts_the_held_turns {
            g.turn.saturating_sub(began).max(out)
        } else {
            out
        }
    }

    /// The best legal site within [`OVERDUE_SETTLER_RADIUS`] tiles and its
    /// worth, each tile of distance charged the deadline's step margin. No
    /// value floor: past this clock any legal city beats the walk. The tile
    /// underfoot counts only when the engine will take a city there.
    pub(in crate::ai::advanced) fn overdue_settler_site(
        &self,
        g: &Game,
        pid: usize,
        uid: u32,
    ) -> Option<(Pos, f64)> {
        let here = g.units[&uid].pos;
        // Unknown terrain on the mirror can be ocean. A plausible walk
        // through fog is still a fallback, behind any confirmed site that
        // passes the ordinary founding, route, threat and Loyalty checks.
        let prefer_seen = self.overdue_prefers_seen_ground(g, pid);
        let confirmed = |pos| {
            prefer_seen
                && !Self::plot_is_unseen(g, pos)
                && !self.named_site_spaced_out(g, pid, uid, pos)
        };
        self.settler_legal_sites_within(g, pid, uid, OVERDUE_SETTLER_RADIUS)
            .into_iter()
            .filter(|pos| *pos != here || g.can_found_city(uid))
            .map(|pos| {
                let walk = f64::from(g.wdist(here, pos));
                (
                    pos,
                    self.settle_value(g, pid, pos) - SETTLER_WALK_DEADLINE_STEP_MARGIN() * walk,
                )
            })
            .max_by(|a, b| {
                confirmed(a.0)
                    .cmp(&confirmed(b.0))
                    .then_with(|| a.1.total_cmp(&b.1))
                    .then_with(|| b.0.cmp(&a.0))
            })
    }

    fn overdue_prefers_seen_ground(&self, g: &Game, pid: usize) -> bool {
        pid == crate::game::MIRRORED_SEAT
            && !g.host_observed.is_empty()
            && self.exhaustion_prefers_seen_ground(g, pid)
    }

    /// An overdue walk can hold a distant site even while a safe, known
    /// city is within this turn's movement. After three turns of the hold,
    /// take such an opportunity only if the original site is still out of
    /// reach. Never send the Settler on another walk or leave it exposed.
    fn overdue_city_this_turn(
        &self,
        g: &Game,
        pid: usize,
        uid: u32,
        old: Pos,
        since: u32,
    ) -> Option<Pos> {
        let unit = &g.units[&uid];
        let here = unit.pos;
        if !self.overdue_prefers_seen_ground(g, pid)
            || g.turn.saturating_sub(since) < 3
            || g.wdist(here, old) <= 1
            || unit.moves_left <= 0.0
        {
            return None;
        }
        self.overdue_site_in_reach(g, pid, uid)
    }

    fn overdue_site_in_reach(&self, g: &Game, pid: usize, uid: u32) -> Option<Pos> {
        let unit = &g.units[&uid];
        let here = unit.pos;
        self.settler_legal_sites_within(g, pid, uid, 1)
            .into_iter()
            .filter(|&site| {
                !Self::plot_is_unseen(g, site)
                    && !self.named_site_spaced_out(g, pid, uid, site)
                    && if site == here {
                        g.can_found_city(uid)
                    } else {
                        g.can_move(uid, site)
                            && unit.moves_left > g.step_cost_for(uid, here, site)
                            && g.route_step(uid, site, 0) == Some(site)
                            && !self.settler_target_has_visible_route_threat(g, pid, uid, site)
                    }
            })
            .map(|site| {
                let walk = f64::from(g.wdist(here, site));
                (
                    site,
                    self.settle_value(g, pid, site) - SETTLER_WALK_DEADLINE_STEP_MARGIN() * walk,
                )
            })
            .filter(|(_, worth)| *worth > 0.0)
            .max_by(|a, b| a.1.total_cmp(&b.1).then_with(|| b.0.cmp(&a.0)))
            .map(|(site, _)| site)
    }

    /// Civ VI sometimes links a computer Settler to its guard at turn end.
    /// Only the guard can move the pair, but the live guard waits for the
    /// Settler. This walk runs before the ordinary escort step. Part them
    /// only to found a city immediately. Check all three actions on
    /// the mirrored board before committing even the first.
    fn overdue_city_beside_guard(&self, g: &mut Game, pid: usize, uid: u32) -> Option<Pos> {
        let unit = &g.units[&uid];
        if unit.linked_to.is_none()
            || unit.moves_left <= 0.0
            || !self.formationless_settler_escort()
            || !self.overdue_prefers_seen_ground(g, pid)
            || g.can_found_city(uid)
        {
            return None;
        }
        // Skip a rehearsal when every visible neighbour is already ruled out.
        if !g.nbrs(unit.pos).into_iter().any(|pos| {
            g.host_observed.contains(&pos)
                && !g.blocked_city_sites.contains(&pos)
                && !g.within_city_range(pos)
        }) {
            return None;
        }
        let part = Action::UnlinkUnits { unit: uid };
        let mut probe = g.clone();
        probe.apply(pid, &part).ok()?;
        let site = self
            .overdue_site_in_reach(&probe, pid, uid)
            .filter(|pos| g.host_observed.contains(pos))?;
        probe
            .apply(
                pid,
                &Action::Move {
                    unit: uid,
                    to: site,
                },
            )
            .ok()?;
        let arrived = probe.units.get(&uid)?;
        if arrived.pos != site || arrived.moves_left <= 0.0 {
            return None;
        }
        probe.apply(pid, &Action::FoundCity { unit: uid }).ok()?;
        g.apply(pid, &part).ok()?;
        Some(site)
    }

    /// The overdue turn: `Some(acted)` when the Settler founded, stepped or
    /// held for its site, `None` with the gene off, inside the overdue
    /// clock, embarked, or when no legal site lies within reach — the
    /// deadline and the ordinary step then run untouched.
    pub(in crate::ai::advanced) fn overdue_settler_step(
        &mut self,
        g: &mut Game,
        pid: usize,
        uid: u32,
    ) -> Option<bool> {
        if !self.overdue_settler_founds_what_it_reaches && !self.overdue_clock_counts_the_held_turns
        {
            return None;
        }
        self.overdue_settler_sites
            .retain(|other, _| g.units.contains_key(other));
        let (began, out) = self.note_settler_walk(g, pid, uid);
        let out = self.overdue_settler_clock(g, began, out);
        let overdue = Self::overdue_settler_turns(g);
        if out < overdue || g.is_embarked(&g.units[&uid]) {
            return None;
        }
        let here = g.units[&uid].pos;
        let limit = g.standard_duration(OVERDUE_SETTLER_HOLD_STANDARD()).max(1);
        let mut held = self.overdue_settler_sites.get(&uid).copied();
        if let Some((site, since)) = held {
            let expired = g.turn.saturating_sub(since) >= limit;
            if expired || self.settler_legal_among(g, pid, uid, vec![site]).is_empty() {
                self.overdue_settler_sites.remove(&uid);
                if expired {
                    self.retire_settler_site(g, uid, site);
                }
                think!(self.journal(), Expansion, Detail,
                       "Overdue settler releases {site:?}";
                       "overdue-settler-founds-what-it-reaches: {}; another site within \
                        {OVERDUE_SETTLER_RADIUS} tiles is picked",
                       if expired { "held to its limit without arriving" }
                       else { "the site stopped passing the founding guards" }; site);
                held = None;
            }
        }
        // The ordinary walk runs while embarked and can replace a fog
        // target with known ground. Do not restore the old guess on every
        // landing. Allow one extra tile only for that existing target:
        // an Australian Settler alternated between shore and sea for a
        // five-tile island. Fresh searches still stop at four tiles.
        if let Some((old, _)) = held {
            if self.overdue_prefers_seen_ground(g, pid) && Self::plot_is_unseen(g, old) {
                if let Some(site) = self.settler_targets.get(&uid).copied().filter(|site| {
                    !Self::plot_is_unseen(g, *site)
                        && g.wdist(here, *site) <= OVERDUE_SETTLER_RADIUS + 1
                        && (*site != here || g.can_found_city(uid))
                        && !self.named_site_spaced_out(g, pid, uid, *site)
                        && !self
                            .settler_legal_among(g, pid, uid, vec![*site])
                            .is_empty()
                }) {
                    self.overdue_settler_sites.insert(uid, (site, g.turn));
                    held = Some((site, g.turn));
                    think!(self.journal(), Expansion, Detail,
                           "Overdue settler keeps the confirmed site at {site:?}";
                           "The previous destination {old:?} is still unseen."; site);
                }
            }
        }
        if let Some(site) = self.overdue_city_beside_guard(g, pid, uid) {
            held = Some((site, g.turn));
            think!(self.journal(), Expansion, Detail,
                   "The overdue Settler leaves its guard to found at {site:?}";
                   "The Settler can found this turn without taking its guard along."; site);
        } else if let Some((old, since)) = held {
            if let Some(site) = self.overdue_city_this_turn(g, pid, uid, old, since) {
                held = Some((site, g.turn));
                think!(self.journal(), Expansion, Detail,
                       "The overdue Settler can found at {site:?} now";
                       "{old:?} is still {} tiles away after {} turns.", g.wdist(here, old), g.turn.saturating_sub(since); site);
            }
        }
        let (site, worth) = match held {
            Some((site, _)) => (site, self.settle_value(g, pid, site)),
            None => {
                let (site, worth) = self.overdue_settler_site(g, pid, uid)?;
                self.overdue_settler_sites.insert(uid, (site, g.turn));
                think!(self.journal(), Expansion, Detail,
                       "Overdue settler takes {site:?}";
                       "{}: {out} turns {} against {overdue}; the best legal site within \
                        {OVERDUE_SETTLER_RADIUS} tiles is worth {worth:.1} net of the walk, and \
                        it is held until the city stands",
                       self.overdue_settler_tag(), self.overdue_settler_clock_name(); site);
                (site, worth)
            }
        };
        if site == here {
            if g.can_found_city(uid) {
                return Some(self.found_overdue_settler(g, pid, uid, out, overdue, worth));
            }
            self.overdue_settler_sites.remove(&uid);
            return None;
        }
        self.settler_targets.insert(uid, site);
        self.settler_relaxed_targets.insert(uid, site);
        self.settler_stalls.remove(&uid);
        self.settler_closest.remove(&uid);
        // The last step onto the site, paid with movement to spare, founds
        // at once: no civilian stands on the tile for a raider to take.
        if g.wdist(here, site) == 1 && g.can_move(uid, site) {
            let left = g.units[&uid].moves_left - g.step_cost_for(uid, here, site);
            if left > 0.0
                && g.apply(
                    pid,
                    &Action::Move {
                        unit: uid,
                        to: site,
                    },
                )
                .is_ok()
            {
                if g.units.get(&uid).is_some_and(|unit| unit.pos == site) && g.can_found_city(uid) {
                    self.found_overdue_settler(g, pid, uid, out, overdue, worth);
                }
                return Some(true);
            }
        }
        if self.settler_step_toward_safe(g, pid, uid, site) {
            return Some(true);
        }
        // The safe step refused every neighbour: a legal city underfoot
        // beats another turn held.
        if g.can_found_city(uid) && !self.settler_legal_among(g, pid, uid, vec![here]).is_empty() {
            let worth = self.settle_value(g, pid, here);
            return Some(self.found_overdue_settler(g, pid, uid, out, overdue, worth));
        }
        think!(self.journal(), Expansion, Detail,
               "Overdue settler holds for {site:?}";
               "overdue-settler-founds-what-it-reaches: no safe step makes progress this \
                turn; it keeps the site rather than walking to another"; site);
        Some(false)
    }

    /// The gene the overdue journal lines name.
    fn overdue_settler_tag(&self) -> &'static str {
        if self.overdue_clock_counts_the_held_turns {
            "overdue-clock-counts-the-held-turns"
        } else {
            "overdue-settler-founds-what-it-reaches"
        }
    }

    /// What the overdue clock counts, for the journal.
    fn overdue_settler_clock_name(&self) -> &'static str {
        if self.overdue_clock_counts_the_held_turns {
            "since the walk began"
        } else {
            "out of a city"
        }
    }

    /// Found underfoot, journaled after the engine answers.
    fn found_overdue_settler(
        &mut self,
        g: &mut Game,
        pid: usize,
        uid: u32,
        out: u32,
        overdue: u32,
        worth: f64,
    ) -> bool {
        let here = g.units[&uid].pos;
        self.overdue_settler_sites.remove(&uid);
        self.settler_targets.remove(&uid);
        self.settler_relaxed_targets.remove(&uid);
        self.settler_stalls.remove(&uid);
        self.settler_blocked_turns.remove(&uid);
        self.settler_closest.remove(&uid);
        let founded = g.apply(pid, &Action::FoundCity { unit: uid }).is_ok();
        if founded {
            think!(self.journal(), Expansion, Decision,
                   "Founding a city at {here:?} on an overdue walk";
                   "{out} turns {} against {overdue}; the site is worth {worth:.1}, \
                    and every turn a Settler walks is a city it is not",
                   self.overdue_settler_clock_name(); here);
        } else {
            think!(self.journal(), Expansion, Detail,
                   "Founding refused at {here:?} on an overdue walk";
                   "the engine would not take the city; the settler will re-plan"; here);
        }
        founded
    }
}

#[cfg(test)]
#[path = "overdue_tests.rs"]
mod tests;
