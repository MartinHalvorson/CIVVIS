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
//! **Inside `settle-sooner`: any warning counts (#6586, 2026-12-04).** The
//! floors above catch a row the lens has already condemned. The same seat's
//! second city was lost to a milder one. Played on from the owner's turn-10
//! save (`settle-check-fogb_10-20261204T1155Z`), its Settler left on turn 15
//! for civ6 (22, 13); on turn 18 the lens read -1 there, -2 on the three
//! plots beside it and -6 on the row south of them, and from turn 19 it
//! listed only that row, at -4. The forecast prices a revolt inside forty
//! turns, so it let the march go on. The city founded at (20, 13) on turn 21
//! read -2.6 Loyalty a turn at once, -8.4 on turn 30 and -17.2 on turn 31,
//! the first turn of a Dark Age. The Dutch city that pressed it was first
//! seen on turn 29. Founded from the turn-20 save the same city was lost on
//! turn 33, twice.
//!
//! All 575 cities founded in the recorded hot seat games with a lens reading
//! of the founding turn or the two before it (2026-12-04; lost, a Loyalty
//! rate of -2 or worse at some turn, or under 80 Loyalty when the recording
//! ends):
//!
//! | the lens, as the Settler last read it | founded | distinct sites | of those sites, lost or losing |
//! | --- | --- | --- | --- |
//! | a warning on the site itself | 4 | 3 | 3 |
//! | none on the site, -3 or worse on a plot beside it | 13 | 5 | 5 |
//! | none on the site, -1 or -2 beside it | 3 | 3 | 2 |
//! | no warning on or beside the site | 555 | 490 | 5 |
//!
//! Replays of one save repeat a founding, so the sites are the count to
//! read: 8 of 8 against 5 of 490. Six of the eight are on the owner's map;
//! off it the first two rows hold 2 of 460 foundings. With
//! `settle-sooner` on as well, a site the lens warns on at all
//! ([`LENS_SITE_WARNING`]) is refused, and so is an unread site beside a
//! plot reading [`LENS_BESIDE_WARNING`] or worse. A walking Settler is asked
//! each turn like any other, so it turns away on the turn the warning
//! appears. The lens lists a plot only while it warns about it, which is why
//! the warning beside the site is read too: the row the city was founded on
//! was no longer listed on the turn it was founded.
//!
//! A board with no lens reading (every engine game) is unchanged.

use super::*;

/// A reading this low one plot from an unread site condemns it.
#[allow(non_snake_case)]
#[inline(always)]
pub(super) fn LENS_BESIDE_FLOOR() -> f64 { crate::ai::knobs::f(916, -15.0) }
/// The lowest value the lens reports; a plot on it two away condemns an
/// unread site.
#[allow(non_snake_case)]
#[inline(always)]
pub(super) fn LENS_FLOOR() -> f64 { crate::ai::knobs::f(918, -20.0) }
/// Inside `settle-sooner`: a reading this low on the site itself refuses it.
/// The lens lists only plots it warns about, so this is any warning at all.
#[allow(non_snake_case)]
#[inline(always)]
pub(super) fn LENS_SITE_WARNING() -> f64 { crate::ai::knobs::f(919, -1.0) }
/// Inside `settle-sooner`: a reading this low one plot from an unread site
/// refuses it. See the table in the module notes.
#[allow(non_snake_case)]
#[inline(always)]
pub(super) fn LENS_BESIDE_WARNING() -> f64 { crate::ai::knobs::f(917, -3.0) }
/// The cached-target drop reason of [`AdvancedAi::lens_refuses_the_march`].
pub(super) const LENS_REFUSES_THE_MARCH: &str =
    "the game's Settler lens reads a revolt at or beside the site";

impl AdvancedAi {
    /// Why `site`, which the lens gives no reading of its own, would not
    /// hold: the nearest condemning reading beside it. `None` with the gene
    /// off, on a board with no reading this turn, and for a site the lens
    /// reads itself (the exact reading is the forecast's to judge).
    ///
    /// Inside `settle-sooner` a warning on the site itself refuses it too,
    /// and a milder reading beside an unread site is enough
    /// ([`LENS_SITE_WARNING`], [`LENS_BESIDE_WARNING`]).
    pub(super) fn lens_beside_the_site_verdict(
        &self,
        g: &Game,
        pid: usize,
        site: Pos,
    ) -> Option<String> {
        if !self.person_units_threaten_civilians {
            return None;
        }
        if let Some(own) = g.native_settlement_pressure(pid, site) {
            return (self.settle_sooner && own <= LENS_SITE_WARNING()).then(|| {
                format!(
                    "the game's Settler lens warns of {own:+.0} Loyalty a turn on the plot \
                     itself, before a city stands there"
                )
            });
        }
        let beside_floor = if self.settle_sooner {
            LENS_BESIDE_WARNING()
        } else {
            LENS_BESIDE_FLOOR()
        };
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
                ((distance == 1 && *pressure <= beside_floor)
                    || (distance == 2 && *pressure <= LENS_FLOOR()))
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
        } else if science_targeted {
            self.settle_site_loyalty_verdict(g, pid, target)
        } else {
            self.settle_site_frontier_loyalty_verdict(g, pid, target)
        };
        verdict.is_some()
    }
}

#[cfg(test)]
mod tests;
