//! `statue-civic-skips-the-tier-two-wait`: an assigned Diplomatic seat sets
//! Civil Engineering, the Statue of Liberty's civic, as its civic goal once
//! the Statue's Harbor is there, without first waiting for a tier-two
//! government civic. The goal also comes ahead of the decisive window's unit
//! civics.
//!
//! **Why (calibrated Deity proxy, Diplomatic lane, 2026-12-16).** These runs
//! used today's live Diplomatic genome, read from the `genome_treatments` of
//! live T11 `civvis-t11-20261216T122450Z`. Over 60 games it won 35. The
//! Statue's four points were the gap: winning seats averaged 3.1 wonder points
//! and losing seats 0.2, and 13 of the 25 losses ended on 18 or 19 points.
//! From sixteen points the calibrated field votes against us on World Leader
//! (`diplomacy/host_world_leader.rs`), so the last points have to come from
//! outside the Congress. Civil Engineering came at a median t131 in wins and
//! t153 in losses.
//!
//! [`AdvancedAi::diplo_statue_civic_goal`]
//! (`diplo-seat-statue-civic-first`, live) names Civil Engineering only once
//! the seat holds Divine Right, Exploration or Reformed Church. In
//! `research.rs` it also ranks below the decisive window's civic (Corps at
//! Nationalism). Three losses were traced:
//! - `…99015` (China) took The Enlightenment and Nationalism after Humanism
//!   (t118-t131), then Mysticism, Theology and Divine Right (t141-t143) for
//!   its tier-two government. Civil Engineering followed at t151. The
//!   Statue was claimed at t164 in a 16-Production city, 38.8 turns from
//!   done, and the seat lost to Science at t184 on 19 points.
//! - `…99000` (China) took no tier-two civic. The goal never named Civil
//!   Engineering, which came at t188 on the road to Global Warming
//!   Mitigation. The seat lost at t194 on 19 points.
//! - `…99024` (Zulu) reached Civil Engineering at t151 and claimed the Statue
//!   at t160, 32.8 turns from done. It lost at t184 on 19 points.
//!
//! The live games agree. In every live Deity game on the ledger where the Statue
//! was offered to us (128), the median offer came at t148. In 12 of the 15
//! live Deity Diplomatic wins it came by t146 (from t124).
//!
//! **What the gene does.** For a seat assigned the Diplomatic lane that has
//! not lost it, with Diplomatic Victory on:
//! - [`AdvancedAi::diplo_statue_civic_goal`] skips its tier-two civic
//!   requirement. The rest of the goal is unchanged: the Statue's Harbor
//!   stands or is queued (or, under `statue-civic-beside-the-harbor`, can be
//!   built in time), Civil Engineering is not yet adopted, and the Statue is
//!   still open.
//! - [`AdvancedAi::statue_civic_outranks_the_window`] puts that goal ahead of
//!   the decisive window's civic. It still comes after the first government,
//!   the great-person and Drama goals, and the match point's civic.
//!
//! The gene works alone; it does not need `diplo-seat-statue-civic-first`.
//! With it off, nothing changes.

use super::*;

impl AdvancedAi {
    /// Whether this seat skips the tier-two civic wait before Civil
    /// Engineering. Always false with the gene off.
    pub(super) fn statue_civic_skips_the_wait(&self, g: &Game, pid: usize) -> bool {
        (self.statue_civic_skips_the_tier_two_wait || matches!(self.hx_statue(g, pid), 3 | 4))
            && !self.lane_lost
            && g.victory_conditions.diplomatic
            && self.active_victory_target(g) == Some(VictoryTarget::Diplomacy)
    }

    /// Civil Engineering, when it goes ahead of the decisive window's civic.
    /// `None` with the gene off, for any seat not on the Diplomatic lane, and
    /// whenever [`Self::diplo_statue_civic_goal`] names nothing.
    pub(super) fn statue_civic_outranks_the_window(
        &self,
        g: &Game,
        pid: usize,
    ) -> Option<&'static str> {
        if !self.statue_civic_skips_the_wait(g, pid) {
            return None;
        }
        self.diplo_statue_civic_goal(g, pid)
    }
}
