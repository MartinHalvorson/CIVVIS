//! `stalled-settler-keeps-its-safe-site`: a Settler past its walk allowance
//! keeps the near site `stalled-settler-takes-a-safe-site` named, while that
//! site stays legal, instead of re-picking every turn.
//!
//! **The finding (Indefinite Benchmarking Tourney, 2026-11-28/29; 8 of 40
//! reviewed games, "settlers-walk-past-patience-late-wave").** Lv 4/8 seats
//! founded cities 22-47 turns after the Settler set out, against the stalled
//! rule's allowance of 20 (Online). `stalled-settler-takes-a-safe-site` was
//! armed and fired in all of them, and the city still came 1-30 turns after
//! its first takeover (141336Z took four sites from t128 to t156). Its
//! journal says why. The rule re-picks the best qualifying
//! site every turn, and when a raider's reach touches the pick's ground it
//! answers nothing, so the ordinary target search takes over again:
//! - `civvis-t7-20261128T154507Z` took (-3, 29) at t132 (27 turns out), then
//!   (-6, 30) at t138, (-3, 29) at t140, (-6, 30) at t146 and (-4, 29) at
//!   t147, and founded at (-6, 32) at t152, 43 turns out. In between, the
//!   ordinary search sent it toward (13, 32), 17 tiles away;
//! - `civvis-t7-20261128T141336Z` took (0, 40), (-2, 42), (1, 41) and
//!   (-1, 42) between t128 and t156 (22 to 47 turns out);
//! - `civvis-t7-20261129T052116Z` took (11, 34) at t81, one tile from the
//!   Settler. The threatened-tile retreat stepped it away at t82 and t83,
//!   the ordinary drop set (11, 34) aside for "step risk above the limit",
//!   the search sent it to (14, 36), (9, 38), (9, 36) and (11, 38), and the
//!   city came at t111, 38 turns out.
//!
//! Over the eight games the ordinary search changed a walking Settler's
//! destination 23-131 times a game, for 4-14 cities founded.
//!
//! The armed raider gene (`raiders-holding-a-settler-are-hunted`, #5727) fired
//! in each of these games. It brings the army to the raiders, but the Settler
//! does not wait for it: it is already walking to another site.
//!
//! **The gene.** When the stalled rule names a site that is not underfoot,
//! the Settler locks onto it ([`AdvancedAi::stalled_settler_locks`]). On each
//! later turn of the stalled walk, before any re-pick:
//! - the lock holds while the site passes every legality and Loyalty guard of
//!   the stalled pick (`settler_legal_among`) and the plan's frozen value
//!   floor. A raider's reach on the site or on the first step does not
//!   break it: the Settler keeps the site as its target, takes the ordinary
//!   safe step toward it, and holds when the safe step refuses every
//!   neighbour, as the raider gene wants;
//! - standing on the site, it founds when the engine allows;
//! - a site that fails a guard (a city is founded within three tiles, the
//!   host blocks the plot, the retreat rule gives up on it) releases the lock
//!   and the stalled rule picks again;
//! - a lock older than [`STALLED_SETTLER_LOCK_STANDARD`] standard turns (ten
//!   on Online) is released, and the site is set aside for this Settler, so
//!   a site that never clears cannot hold it for ever.
//!
//! The safe step, the flee and the threatened-tile retreat, and the founding
//! guards are the ones already used. With the gene off nothing changes.

use super::*;
use crate::think;

/// Standard turns a stalled Settler holds one locked site before the lock is
/// released and the site set aside: ten turns on Online speed, half the
/// stalled rule's own allowance.
pub(super) const STALLED_SETTLER_LOCK_STANDARD: u32 = 15;

impl AdvancedAi {
    /// Whether the locked `site` still passes the stalled pick's guards for
    /// this Settler: every legality and Loyalty guard of the founding, and
    /// the plan's frozen value floor. The hostile reach is deliberately not
    /// read.
    pub(super) fn stalled_settler_lock_holds(
        &self,
        g: &Game,
        pid: usize,
        uid: u32,
        site: Pos,
    ) -> bool {
        !self.settler_legal_among(g, pid, uid, vec![site]).is_empty()
            && self.stalled_settler_clears_floor(g, pid, uid, site)
    }

    /// The locked site's turn of a stalled walk: `Some(acted)` when the lock
    /// held (the Settler founded, stepped toward its site, or held for it),
    /// `None` with the gene off, with no lock, or when the lock was released.
    /// The stalled rule then picks again.
    pub(super) fn stalled_settler_locked_step(
        &mut self,
        g: &mut Game,
        pid: usize,
        uid: u32,
        out: u32,
        allowance: u32,
    ) -> Option<bool> {
        if !self.stalled_settler_keeps_its_safe_site {
            return None;
        }
        self.stalled_settler_locks
            .retain(|other, _| g.units.contains_key(other));
        let (site, since) = self.stalled_settler_locks.get(&uid).copied()?;
        let here = g.units[&uid].pos;
        let limit = g.standard_duration(STALLED_SETTLER_LOCK_STANDARD).max(1);
        let held_for = g.turn.saturating_sub(since);
        if held_for >= limit {
            self.stalled_settler_locks.remove(&uid);
            self.settler_dead_sites.entry(uid).or_default().insert(
                site,
                g.turn + g.standard_duration(SETTLER_DEAD_SITE_AVOID_TURNS),
            );
            think!(self.journal(), Expansion, Detail,
                   "Stalled settler releases {site:?}";
                   "stalled-settler-keeps-its-safe-site: held {held_for} turns against a \
                    limit of {limit}; the site is set aside for this Settler and the stalled \
                    rule picks again"; site);
            return None;
        }
        if !self.stalled_settler_lock_holds(g, pid, uid, site) {
            self.stalled_settler_locks.remove(&uid);
            think!(self.journal(), Expansion, Detail,
                   "Stalled settler releases {site:?}";
                   "stalled-settler-keeps-its-safe-site: the site no longer passes the \
                    founding guards or the plan's floor; the stalled rule picks again"; site);
            return None;
        }
        let worth = self.settle_value(g, pid, site);
        if site == here {
            if g.can_found_city(uid) {
                return Some(self.found_stalled_settler(g, pid, uid, out, allowance, worth));
            }
            self.stalled_settler_locks.remove(&uid);
            return None;
        }
        if self.settler_targets.get(&uid) != Some(&site) {
            think!(self.journal(), Expansion, Detail,
                   "Stalled settler keeps its site at {site:?}";
                   "stalled-settler-keeps-its-safe-site: {out} turns out against an allowance \
                    of {allowance}; the site named {held_for} turn(s) ago still passes every \
                    founding guard (worth {worth:.1}), so no other site is picked"; site);
        }
        self.settler_targets.insert(uid, site);
        self.settler_relaxed_targets.insert(uid, site);
        self.settler_stalls.remove(&uid);
        self.settler_closest.remove(&uid);
        if self.settler_step_toward_safe(g, pid, uid, site) {
            return Some(true);
        }
        think!(self.journal(), Expansion, Detail,
               "Stalled settler holds for its site at {site:?}";
               "stalled-settler-keeps-its-safe-site: no safe step makes progress this turn; \
                it keeps the site rather than walking to another"; site);
        Some(false)
    }
}

#[cfg(test)]
mod tests;
