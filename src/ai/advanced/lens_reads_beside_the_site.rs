//! The game's Settler lens beside a site it gives no reading for (inside
//! `person-units-threaten-civilians`, so a person's game only).
//!
//! **Why (owner's hot seat game `p5-pericles-20261204T0221Z`, seat p2,
//! Macedon, Online speed; replayed in real Civilization VI from its turn-24
//! save, run `settle-check-new-20261204T0636Z`, 2026-12-03).** The seat
//! entered a Dark Age on turn 31 beside a Deity neighbour, and the lens
//! (`Map.GetContinentPlotsLoyalty`, mirrored into
//! [`Game::native_settlement_pressure`]) read -20 on every plot of the row
//! four tiles south of the capital. The lens lists only the plots it
//! currently shows a warning for, so the row behind that one carried no
//! reading while it stood out of sight. The Settler trained on turn 34 was
//! refused the three best sites on the -20 row ("the native nearby-city
//! pressure would leave the city losing 23.0 Loyalty a turn"), fell back to
//! a site one plot farther out that "still passes" the modelled forecast,
//! walked two turns, and abandoned it on arrival when the lens read -20
//! there too. Its next targets repeated this; it had founded nothing by
//! turn 45 and the seat stood at two cities.
//!
//! **The rule.** Nearby-city pressure falls by a tenth a tile from each
//! city, so neighbouring plots differ by a few points at most. With the gene
//! on, a site the lens gives no reading for is refused when a plot beside it
//! reads [`LENS_BESIDE_FLOOR`] or worse, or a plot two away reads the lens's
//! own floor [`LENS_FLOOR`]
//! ([`AdvancedAi::lens_beside_the_site_verdict`], asked wherever the native
//! protections are: the ordinary, relaxed and watchdog verdicts). A marching
//! Settler's cached target is asked the same question each turn, and its
//! arrival verdict as soon as the lens reads the target itself, instead of
//! only on arrival ([`AdvancedAi::lens_refuses_the_march`]).
//!
//! A board with no lens reading (every engine game) is unchanged.

use super::*;

/// A reading this low one plot from an unread site condemns it.
pub(super) const LENS_BESIDE_FLOOR: f64 = -15.0;
/// The lowest value the lens reports; a plot on it two away condemns an
/// unread site.
pub(super) const LENS_FLOOR: f64 = -20.0;
/// The cached-target drop reason of [`AdvancedAi::lens_refuses_the_march`].
pub(super) const LENS_REFUSES_THE_MARCH: &str =
    "the game's Settler lens reads a revolt at or beside the site";

impl AdvancedAi {
    /// Why `site`, which the lens gives no reading of its own, would not
    /// hold: the nearest condemning reading beside it. `None` with the gene
    /// off, on a board with no reading this turn, and for a site the lens
    /// reads itself (the exact reading is the forecast's to judge).
    pub(super) fn lens_beside_the_site_verdict(
        &self,
        g: &Game,
        pid: usize,
        site: Pos,
    ) -> Option<String> {
        if !self.person_units_threaten_civilians
            || g.native_settlement_pressure(pid, site).is_some()
        {
            return None;
        }
        let reading = g
            .observed_settlement_loyalty
            .as_deref()
            .filter(|reading| reading.player == pid && reading.turn == g.turn)?;
        reading
            .plots
            .iter()
            .filter(|(_, pressure)| pressure.is_finite())
            .filter_map(|(plot, pressure)| {
                let distance = g.wdist(*plot, site);
                ((distance == 1 && *pressure <= LENS_BESIDE_FLOOR)
                    || (distance == 2 && *pressure <= LENS_FLOOR))
                    .then_some((distance, *pressure))
            })
            .min_by(|left, right| left.0.cmp(&right.0).then(left.1.total_cmp(&right.1)))
            .map(|(distance, pressure)| {
                format!(
                    "the game's Settler lens reads {pressure:+.0} Loyalty a turn {distance} \
                     plot(s) from it and gives this plot no reading of its own"
                )
            })
    }

    /// Whether the Settler `uid`, marching to its cached `target`, should
    /// drop it now: the lens reads the target or condemns a plot beside it,
    /// and the verdict its arrival would be given refuses it. Always false
    /// with the gene off and on a board with no lens reading.
    pub(super) fn lens_refuses_the_march(
        &self,
        g: &Game,
        pid: usize,
        uid: u32,
        target: Pos,
    ) -> bool {
        if !self.person_units_threaten_civilians {
            return false;
        }
        if self.lens_beside_the_site_verdict(g, pid, target).is_some() {
            return true;
        }
        if g.native_settlement_pressure(pid, target).is_none() {
            return false;
        }
        // The arrival's own choice of verdict: see `advanced_settler_step`.
        let science_targeted = self.active_victory_target(g) == Some(VictoryTarget::Science);
        let relaxed =
            self.settler_never_idles && self.settler_relaxed_targets.get(&uid) == Some(&target);
        let verdict = if relaxed && !science_targeted {
            self.relaxed_arrival_verdict(g, pid, target)
        } else if self.base.loyalty_rate_alarm || science_targeted {
            self.settle_site_loyalty_verdict(g, pid, target)
        } else {
            self.settle_site_frontier_loyalty_verdict(g, pid, target)
        };
        verdict.is_some()
    }
}

#[cfg(test)]
mod tests;
