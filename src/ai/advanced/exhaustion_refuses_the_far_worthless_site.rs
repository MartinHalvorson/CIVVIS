//! `exhaustion-refuses-the-far-worthless-site`: a stranded Settler's last
//! fallback does not send it across the map to a site worth nothing.
//!
//! ## The finding (live, 141 runs of 2026-12-12/13)
//!
//! `settler-never-idles` asks wider questions when the ranked search finds
//! nothing. Its last tier, `exhaustion_legal_site` ("Settler takes the safest
//! reachable legal site"), takes the best legal plot within the stranded
//! radius, and that radius is the whole map once Shipbuilding is known. Unlike
//! the ranked tiers, which `settler-target-floor` keeps to sites worth the
//! walk, it has no worth floor.
//!
//! - 1,346 Settler-turns of 13,090 marching turns, in 70 of the 141 runs,
//!   marched to a site whose `settle_value` was zero or below; 1,002 of them
//!   were 8 or more tiles from it.
//! - The last tier picked a site more than 6 tiles off and worth zero or less
//!   269 times in 43 runs, from 7 to 37 tiles away.
//! - Of the 88 Settlers that marched 8 or more tiles to such a site, 32 ever
//!   founded a city; 23 were gone before the game ended without founding
//!   (most were captured), and 33 were still walking at the end.
//! - Deity `civvis-t12-20261213T162503Z` held three cities all game. Its
//!   Settler 917514 lived from t42 to t179; at t175 the last tier sent it
//!   from (46, 31) to (-5, 10), "23 tiles away", "the site is worth -90.5".
//!   Settler 1245198 lived from t49 to t179 the same way.
//!
//! ## What the gene does
//!
//! In the last tier, a plot more than [`EXHAUSTION_WORTHLESS_NEAR_TILES`]
//! tiles from the Settler whose `settle_value` is zero or below is not a
//! candidate. Plots within that reach stay candidates whatever they are
//! worth, so a Settler with legal ground near it still founds there. When
//! nothing is left, the tier returns no site and the stranded hold runs, as
//! it does today when no legal plot is reachable. The ranked tiers, the
//! Loyalty and safety guards, and every other path are unchanged. Off,
//! nothing changes.

use super::AdvancedAi;
use crate::game::Game;
use crate::think;
use crate::Pos;

/// How far the last tier may still send a Settler to a site worth nothing:
/// about two turns of a Settler's walk on open ground.
pub(crate) const EXHAUSTION_WORTHLESS_NEAR_TILES: i32 = 6;

impl AdvancedAi {
    /// Whether `site`, worth `worth`, is a far worthless plot for a Settler
    /// at `from`: more than [`EXHAUSTION_WORTHLESS_NEAR_TILES`] tiles off and
    /// worth zero or less.
    pub(super) fn exhaustion_site_far_and_worthless(
        g: &Game,
        from: Pos,
        site: Pos,
        worth: f64,
    ) -> bool {
        g.wdist(from, site) > EXHAUSTION_WORTHLESS_NEAR_TILES && worth <= 0.0
    }

    /// `exhaustion-refuses-the-far-worthless-site`: drop the far worthless
    /// plots from the last tier's candidates. A no-op with the gene off.
    pub(super) fn exhaustion_refuse_far_worthless(
        &self,
        g: &Game,
        pid: usize,
        from: Pos,
        legal: &mut Vec<(Pos, f64)>,
    ) {
        if !self.exhaustion_refuses_the_far_worthless_site {
            return;
        }
        let before = legal.len();
        let mut worst: Option<(Pos, f64)> = None;
        legal.retain(|(site, _)| {
            if g.wdist(from, *site) <= EXHAUSTION_WORTHLESS_NEAR_TILES {
                return true;
            }
            let worth = self.settle_value(g, pid, *site);
            if Self::exhaustion_site_far_and_worthless(g, from, *site, worth) {
                if worst.is_none_or(|(_, low)| worth < low) {
                    worst = Some((*site, worth));
                }
                return false;
            }
            true
        });
        let refused = before - legal.len();
        if let Some((site, worth)) = worst {
            think!(self.journal(), Expansion, Detail,
                   "Stranded Settler refuses {refused} far worthless site(s)";
                   "exhaustion-refuses-the-far-worthless-site: each is more than \
                    {EXHAUSTION_WORTHLESS_NEAR_TILES} tiles off and worth zero or less \
                    (the lowest {worth:.1} at {site:?}); {} candidate(s) remain", legal.len();
                   site);
        }
    }
}

#[cfg(test)]
mod tests;
