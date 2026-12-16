//! `statue-civic-before-the-match-point`: the Diplomatic match point's
//! Global Warming Mitigation goal waits while the Statue of Liberty's Civil
//! Engineering goal stands.
//!
//! **Why (calibrated Deity proxy, 2026-12-15, live genome with
//! `diplomat-budgets-the-congress` and the Statue genes).**
//! `diplo-match-point-beelines-the-points` makes Global Warming Mitigation
//! the civic goal from sixteen points, "until adopted", ahead of
//! `diplo-seat-statue-civic-first`'s Civil Engineering. Global Warming
//! Mitigation is one point, an era-8 civic of 3,200 Culture (1,600 on
//! Online). Civil Engineering is the Statue's civic: one civic past
//! Mercantilism, and the Statue is four points. The match point was written
//! for a seat on 18 points at t180-200 (`civvis-20261030T111154Z`). With
//! `diplomat-budgets-the-congress`, the seat reaches sixteen points by
//! about t130, often before Civil Engineering. The civic slot then walks
//! the long road to Global Warming Mitigation, through Colonialism,
//! Nationalism, Natural History and Conservation, and Civil Engineering
//! comes 12-33 turns late.
//!
//! In 30 journaled games (seeds `2026121599000..029`), the match point
//! took the slot before Civil Engineering on six seats. Four of them lost
//! on 17-19 points:
//! - seed `…025`: Mercantilism t134, Civil Engineering t163, Statue
//!   started t168, lost to Science at t179 on 18 points;
//! - seed `…029`: t127, t160, started t166, lost at t171 on 19 points;
//! - seed `…011`: t132, t150, never started, lost at t182 on 18 points;
//! - seed `…022`: t129, t148, never started, lost at t163 on 17 points.
//!
//! The other 24 seats adopted Civil Engineering 7 turns after
//! Mercantilism (median).
//!
//! **What it does.** With the gene on, the match point's civic goal is
//! `None` while [`AdvancedAi::diplo_statue_civic_goal`] names Civil
//! Engineering: the Statue is still open, a tier-two government civic is
//! in hand, a Harbor for it stands or is queued (or, under
//! `statue-civic-beside-the-harbor`, can be built in time). The research
//! order then reaches the Statue's own arm. Once Civil Engineering is
//! adopted, or the Statue is gone, the match point resumes. Seasteads, the
//! match point's research goal, is unchanged. With the gene off, nothing
//! changes.

use super::*;

impl AdvancedAi {
    /// Whether the Statue's civic goal goes ahead of the match point's: the
    /// gene is on and the Statue's goal stands. Always false with the gene
    /// off.
    pub(super) fn statue_civic_goes_first(&self, g: &Game, pid: usize) -> bool {
        self.statue_civic_before_the_match_point && self.diplo_statue_civic_goal(g, pid).is_some()
    }
}
