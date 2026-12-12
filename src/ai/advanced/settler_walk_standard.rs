//! The walk standard: a Settler's fast foundings and its threat detours are
//! judged against the best site it has been sent to that can still take a
//! city, priced without the hostiles standing on it today.
//!
//! ## What the live game says (forensic of 2026-12-12)
//!
//! Deity Georgia, 6-player Continents, Online, culture target:
//! `civvis-t11-20261212T060100Z`, a polar start (the capital on row 8 of
//! 46) under barbarian raiders. Settler 393220 left the capital on turn 15
//! for (17, 10), a site worth 183.9. In six turns it was re-aimed three
//! times, each time at "the best safe alternate": 155.9, 134.1, then on
//! turn 21 a snow-hills tile on the polar coast at 76.0, read as 61.0 two
//! turns later. On turn 25 `score-seat-founds-early` took over and froze
//! its floor at half the plan the Settler then held. A snow tile on the ice
//! edge, worth 34.2, cleared it, and on turn 31 the Settler founded the
//! empire's second city there ("Founding a city at (26, 3) for the score"),
//! the same turn the rule had named (26, 7) at 105.3 four tiles away and
//! the safe-step guard had held the first step toward it. At turn 189 that
//! city made 9 Production and 3.6 Science at population 6.
//!
//! `settler-walk-deadline` says of its floor "the deadline trades a better
//! city for a nearer one, never a plan for a wasteland", and
//! `stalled-settler-takes-a-safe-site` that "a retarget cannot lower it".
//! Both held only from the takeover on. Before it, each threat detour had
//! already replaced the plan the floor is read from, and the plan's worth
//! is read net of the hostiles on it. Ground no hostile reaches is, on a
//! polar start, the pole.
//!
//! Over the 49 live games of 2026-12-11/12 that kept a journal (495
//! foundings): 94 threat detours in 25 games, 11 of the 86 with an earlier
//! plan (13%) to an alternate worth under half the best site that Settler
//! had been sent to, and 22 cities founded on a snow centre, in 15 games.
//! Cities founded by turn 60 on warm ground ended at a median population
//! 11.5 with 33 Production and 29 Science; the two on snow at 6.5, 14 and 9.
//!
//! ## What the standard does
//!
//! Every site a Settler is sent to is remembered for that Settler
//! (`settler_walk_plans`): the plan it holds when its turn begins, and the
//! plan a threat detour is about to replace. The standard is the best of
//! them that can still take a city (a legal site the host has not blocked,
//! with no capture scar, that no other Settler of ours is walking to),
//! priced as [`AdvancedAi::settle_value_unthreatened`] reads it: the site's
//! worth with no visible hostile counted. A site a threat set aside stays
//! in the standard; a site somebody settled leaves it.
//!
//! Two rules read it, with [`SETTLER_WALK_DEADLINE_VALUE_SHARE`] (half):
//!
//! - **The fast foundings.** The value floor of `settler-walk-deadline`,
//!   `stalled-settler-takes-a-safe-site` and `score-seat-founds-early` is
//!   that share of the standard, never less than the same share of the plan
//!   the Settler holds, which is what it was before. With one plan and no
//!   hostile on it the floor is unchanged.
//! - **The threat detour.** Under `detour-keeps-the-site-worth` the detour
//!   already refuses an alternate worth under 60% of the site it leaves.
//!   That site is one link of the walk, priced with today's hostiles on it:
//!   the gene was on in the game above and every link passed. The alternate
//!   must now also clear that share of the standard, or the threatened site
//!   is kept, exactly as when no safe alternate exists.
//!
//! `overdue-settler-founds-what-it-reaches` is untouched: half again past
//! the deadline it takes the best legal site with no floor, by design.
//!
//! All four genes are in the deployment genome, so the live seat plays
//! this with nothing new to arm. Nothing is remembered and nothing is
//! refused with all four off, so every such arm is byte-identical. Grep
//! the journal for `walk standard`.

use super::settler_walk_deadline::SETTLER_WALK_DEADLINE_VALUE_SHARE;
use super::AdvancedAi;
use crate::game::Game;
use crate::think;
use crate::Pos;

impl AdvancedAi {
    /// Whether anything reads the standard: one of the three fast foundings
    /// or `detour-keeps-the-site-worth` is on.
    pub(super) fn settler_walk_standard_on(&self) -> bool {
        self.score_seat_founds_early
            || self.stalled_settler_takes_a_safe_site
            || self.settler_walk_deadline
            || self.detour_keeps_the_site_worth
    }

    /// Remember `site` as one this Settler has been sent to.
    pub(super) fn note_settler_plan_site(&mut self, uid: u32, site: Pos) {
        if self.settler_walk_standard_on() {
            self.settler_walk_plans.entry(uid).or_default().insert(site);
        }
    }

    /// Remember the plan this Settler holds as its turn begins.
    pub(super) fn note_settler_plan(&mut self, uid: u32) {
        if let Some(site) = self.settler_targets.get(&uid).copied() {
            self.note_settler_plan_site(uid, site);
        }
    }

    /// Whether a remembered site can still take a city of this Settler's: a
    /// legal site the host has not blocked, with no capture scar, that no
    /// other Settler of ours is walking to. A threat deferral, a stall
    /// set-aside and a dead-site timer are not asked: they pass.
    fn settler_plan_site_is_open(&self, g: &Game, pid: usize, uid: u32, site: Pos) -> bool {
        self.base.valid_settle_site(g, pid, site)
            && !g.blocked_city_sites.contains(&site)
            && !self.settler_capture_scars.contains_key(&site)
            && !self.settler_target_reserved_by_other(g, pid, uid, site)
    }

    /// The standard of this Settler's walk: the best site it has been sent
    /// to that can still take a city, and its worth with no visible hostile
    /// counted. `None` before it has been sent anywhere, and once every
    /// site it was sent to is closed.
    pub(super) fn settler_walk_standard(
        &self,
        g: &Game,
        pid: usize,
        uid: u32,
    ) -> Option<(Pos, f64)> {
        self.settler_walk_plans
            .get(&uid)?
            .iter()
            .filter(|site| self.settler_plan_site_is_open(g, pid, uid, **site))
            .map(|site| (*site, self.settle_value_unthreatened(g, pid, *site)))
            .max_by(|a, b| a.1.total_cmp(&b.1).then(b.0.cmp(&a.0)))
    }

    /// The value floor of this Settler's fast foundings: half the standard,
    /// never less than half the plan it holds. `None` with neither.
    pub(super) fn settler_walk_floor(&self, g: &Game, pid: usize, uid: u32) -> Option<f64> {
        let plan = self
            .settler_targets
            .get(&uid)
            .map(|target| self.settle_value(g, pid, *target));
        let standard = self
            .settler_walk_standard(g, pid, uid)
            .map(|(_, worth)| worth);
        let held = match (plan, standard) {
            (Some(plan), Some(standard)) => plan.max(standard),
            (plan, standard) => plan.or(standard)?,
        };
        Some(held * SETTLER_WALK_DEADLINE_VALUE_SHARE)
    }

    /// Journal a takeover whose floor the standard set above the plan's.
    pub(super) fn journal_walk_standard_floor(&self, g: &Game, pid: usize, uid: u32, rule: &str) {
        let Some((site, standard)) = self.settler_walk_standard(g, pid, uid) else {
            return;
        };
        let plan = self.settler_targets.get(&uid).copied();
        let plan_worth = plan.map(|target| self.settle_value(g, pid, target));
        if plan_worth.is_some_and(|worth| worth >= standard) {
            return;
        }
        let floor = standard * SETTLER_WALK_DEADLINE_VALUE_SHARE;
        let held = match (plan, plan_worth) {
            (Some(target), Some(worth)) => {
                format!("the plan it holds, {target:?}, is worth {worth:.1}")
            }
            _ => "it holds no plan".to_string(),
        };
        think!(self.journal(), Expansion, Detail,
               "Settler's fast founding is held to its walk standard";
               "{rule}: the floor is {floor:.1}, half of the {standard:.1} at {site:?}, the best \
                site this Settler has been sent to that can still take a city; {held}";
               site);
    }

    /// Whether a threat detour's safe alternate clears the walk standard.
    /// Journals the refusal. `true` with no standard yet.
    pub(super) fn detour_alternate_clears_walk_standard(
        &self,
        g: &Game,
        pid: usize,
        uid: u32,
        target: Pos,
        alternate: Pos,
    ) -> bool {
        let Some((site, standard)) = self.settler_walk_standard(g, pid, uid) else {
            return true;
        };
        let floor = standard * SETTLER_WALK_DEADLINE_VALUE_SHARE;
        let worth = self.settle_value(g, pid, alternate);
        if worth >= floor {
            return true;
        }
        think!(self.journal(), Expansion, Detail,
               "Settler keeps {target:?}: the safe alternate is under its walk standard";
               "{alternate:?} is worth {worth:.1}, under the floor of {floor:.1}: half of the \
                {standard:.1} at {site:?}, the best site this Settler has been sent to that can \
                still take a city; a threat defers a site, it does not lower the bar";
               target);
        false
    }
}

#[cfg(test)]
mod tests;
