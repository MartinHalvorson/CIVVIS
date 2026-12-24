//! `hidden-border-yields-to-our-pressure`: the settle veto for a site within
//! five tiles of a rival border whose city may be hidden
//! (`frontier-loyalty`'s unresolved-border arm) yields where our own cities
//! already press the site with [`HIDDEN_BORDER_OWN_PRESSURE`] or more.
//!
//! **Why (live Immortal Pericles, 2026-10-30).** On crowded Immortal maps the
//! veto set aside most remaining sites, and the Settler walked to fallback
//! sites eight to ten tiles out:
//! - civvis-20261030T123145Z, at peace, held a Settler born at t50 still
//!   walking at t80 after sixteen "rival border whose city may be hidden"
//!   refusals and three "Stranded Settler sets aside N unpriceable sites";
//!   the empire stood at four cities at t78 against the leader's seven and
//!   retired at t88 under the production rule (24% of the leader's).
//! - 120109Z logged 45 such refusals, 131948Z nine.
//!
//! The veto exists because the forecast cannot price a city it cannot see.
//! But a site our own cities already press is not a frontier colony: the
//! Loyalty model sums every city within nine tiles, each by its population
//! times its closeness (`10 - distance`), and a site inside the empire's
//! own pressure keeps that counterweight from the turn it is founded.
//!
//! **What the gene does.** The unresolved-border arm is skipped when the sum
//! over our cities within nine tiles of `population × (10 − distance)`
//! reaches `HIDDEN_BORDER_OWN_PRESSURE` and the visible border does not
//! suggest a city within three tiles. Every other arm of the verdict —
//! a measured native pressure, ground beyond our Loyalty reach, a visible
//! major city's forecast revolt — still refuses. Off, nothing changes.

use super::*;

/// Our own Loyalty pressure on a site, summed `population × (10 − distance)`
/// over our cities within nine tiles, at which the unresolved-border veto
/// yields: one city of four citizens five tiles away, or of five six tiles
/// away.
///
/// Version one's bar of 30 tripped two to five times a game against 21-28
/// refusals in the four veto-heavy Immortal seats of 2026-10-30 (223051Z,
/// 212224Z, 201608Z, 220042Z): the refused sites read a median of 12-24,
/// with our nearest city a median five to six tiles off. The sites it did
/// admit, at 32-37, held their Loyalty rising six to twenty a turn, and no
/// city was lost to Loyalty. Twenty admits roughly half the refused sites.
pub(super) const HIDDEN_BORDER_OWN_PRESSURE: i64 = 20;

impl AdvancedAi {
    /// Our own cities' Loyalty pressure on `site`; see the module.
    pub(super) fn own_loyalty_pressure(g: &Game, pid: usize, site: Pos) -> i64 {
        g.cities
            .values()
            .filter(|city| city.owner == pid)
            .map(|city| {
                let distance = i64::from(g.wdist(city.pos, site));
                if distance > 9 {
                    0
                } else {
                    i64::from(city.pop.max(0)) * (10 - distance)
                }
            })
            .sum()
    }

    /// Our pressure at `site` when this gene is what let a Settler found there:
    /// the site lies beside an unresolved major border and the veto yielded.
    /// Read BEFORE the founding (the new city changes the sum). `None`
    /// otherwise, and always with the gene off.
    pub(super) fn hidden_border_yield_before_founding(
        &self,
        g: &Game,
        pid: usize,
        site: Pos,
    ) -> Option<i64> {
        (self.frontier_loyalty
            && Self::beside_unresolved_major_border(g, site)
            && self.hidden_border_yields(g, pid, site))
        .then(|| Self::own_loyalty_pressure(g, pid, site))
    }

    /// Journals a founding this gene allowed, so the live guard can key a
    /// Loyalty loss to the exact site.
    pub(super) fn note_hidden_border_founding(&self, site: Pos, yielded: Option<i64>) {
        if let Some(pressure) = yielded {
            think!(self.journal(), Expansion, Decision,
                   "Hidden-border veto yields at {site:?}";
                   "hidden-border-yields-to-our-pressure: our Loyalty pressure {pressure} against \
                    a bar of {HIDDEN_BORDER_OWN_PRESSURE}, beside a rival border whose city may be \
                    hidden"; site);
        }
    }

    /// Our cities can hold a frontier town, but they cannot waive the host's
    /// city spacing rule. In civvis-t11-20261209T013300Z the host refused
    /// six sites on turns 43–47 before Quito came into view on turn 48.
    /// Two unexplained border tiles within two steps can be the first ring
    /// of a city on their shared unknown neighbour, at most three steps
    /// from the site. Recheck the evidence each time the map changes.
    fn likely_hidden_city_near_site(g: &Game, site: Pos) -> bool {
        let mut seen = BTreeSet::new();
        for border in g.wdisk(site, 2) {
            if !g.unseen_major_borders.contains(&border) {
                continue;
            }
            for centre in g.nbrs(border) {
                if centre != site
                    && g.map
                        .get(centre)
                        .is_some_and(|tile| g.rules.is_unknown(tile))
                    && !seen.insert(centre)
                    && g.cities.values().all(|c| g.wdist(centre, c.pos) >= 4)
                {
                    return true;
                }
            }
        }
        false
    }

    /// Whether the unresolved-border veto yields to domestic pressure.
    pub(super) fn hidden_border_yields(&self, g: &Game, pid: usize, site: Pos) -> bool {
        self.hidden_border_yields_to_our_pressure
            && Self::own_loyalty_pressure(g, pid, site) >= HIDDEN_BORDER_OWN_PRESSURE
            && !Self::likely_hidden_city_near_site(g, site)
    }
}

#[cfg(test)]
mod tests;
