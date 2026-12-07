//! `overdue-settler-founds-what-it-reaches`: a Settler half again past its
//! walk deadline holds one legal site within four tiles and founds there.
//! See the module notes on `advanced/settler_walk_deadline.rs`.

use super::super::{AdvancedAi, SETTLER_DEAD_SITE_AVOID_TURNS};
use super::SETTLER_WALK_DEADLINE_STEP_MARGIN;
use crate::game::{Action, Game};
use crate::think;
use crate::Pos;

/// How far the overdue Settler looks: four tiles, two turns of a Settler's
/// walk on open ground, the reach `stalled-settler-takes-a-safe-site` uses.
pub const OVERDUE_SETTLER_RADIUS: i32 = 4;

/// Standard turns the overdue Settler holds one site before it is set aside
/// for this Settler and another is picked: ten turns on Online speed.
pub const OVERDUE_SETTLER_HOLD_STANDARD: u32 = 15;

impl AdvancedAi {
    /// Turns out of a city past which a walk is overdue: the deadline and
    /// half again (24 on Online speed, against a deadline of 16).
    pub(in crate::ai::advanced) fn overdue_settler_turns(g: &Game) -> u32 {
        let deadline = Self::settler_walk_deadline_turns(g);
        deadline + deadline.div_ceil(2)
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
        self.settler_legal_sites_within(g, pid, uid, OVERDUE_SETTLER_RADIUS)
            .into_iter()
            .filter(|pos| *pos != here || g.can_found_city(uid))
            .map(|pos| {
                let walk = f64::from(g.wdist(here, pos));
                (
                    pos,
                    self.settle_value(g, pid, pos) - SETTLER_WALK_DEADLINE_STEP_MARGIN * walk,
                )
            })
            .max_by(|a, b| a.1.total_cmp(&b.1).then(b.0.cmp(&a.0)))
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
        if !self.overdue_settler_founds_what_it_reaches {
            return None;
        }
        self.overdue_settler_sites
            .retain(|other, _| g.units.contains_key(other));
        let (_, out) = self.note_settler_walk(g, pid, uid);
        let overdue = Self::overdue_settler_turns(g);
        if out < overdue || g.is_embarked(&g.units[&uid]) {
            return None;
        }
        let here = g.units[&uid].pos;
        let limit = g.standard_duration(OVERDUE_SETTLER_HOLD_STANDARD).max(1);
        let mut held = self.overdue_settler_sites.get(&uid).copied();
        if let Some((site, since)) = held {
            let expired = g.turn.saturating_sub(since) >= limit;
            if expired || self.settler_legal_among(g, pid, uid, vec![site]).is_empty() {
                self.overdue_settler_sites.remove(&uid);
                if expired {
                    self.settler_dead_sites.entry(uid).or_default().insert(
                        site,
                        g.turn + g.standard_duration(SETTLER_DEAD_SITE_AVOID_TURNS),
                    );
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
        let (site, worth) = match held {
            Some((site, _)) => (site, self.settle_value(g, pid, site)),
            None => {
                let (site, worth) = self.overdue_settler_site(g, pid, uid)?;
                self.overdue_settler_sites.insert(uid, (site, g.turn));
                think!(self.journal(), Expansion, Detail,
                       "Overdue settler takes {site:?}";
                       "overdue-settler-founds-what-it-reaches: {out} turns out of a city \
                        against {overdue}; the best legal site within {OVERDUE_SETTLER_RADIUS} \
                        tiles is worth {worth:.1} net of the walk, and it is held until the \
                        city stands"; site);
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
                   "{out} turns out of a city against {overdue}; the site is worth {worth:.1}, \
                    and every turn a Settler walks is a city it is not"; here);
        } else {
            think!(self.journal(), Expansion, Detail,
                   "Founding refused at {here:?} on an overdue walk";
                   "the engine would not take the city; the settler will re-plan"; here);
        }
        founded
    }
}
