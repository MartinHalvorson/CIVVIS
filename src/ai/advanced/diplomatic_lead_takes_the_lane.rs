//! `diplomatic-lead-takes-the-lane`: a seat that leads the World Congress on
//! Diplomatic Victory Points while its own lane trails takes the Diplomatic
//! lane.
//!
//! An assigned lane maps straight to its grand strategy ("following the
//! assigned victory lane", `assessment.rs`), and nothing retargets it while
//! the seat is at peace. Diplomatic Victory Points still pile up off the
//! Diplomacy lane: competitions, Congress resolutions, the Statue claim. In
//! 7 of 40 reviewed tourney games (2026-12-04, six at Lv 8) the seat led
//! every Congress for 40+ turns and never pushed the points home:
//!
//! | game | points (ours v next) | own lane |
//! |---|---|---|
//! | `civvis-t11-20261204T234201Z` | 9 v 6 t113 → 16 v 10 t177 | Science 319 v 825 a turn |
//! | `civvis-t11-20261205T003134Z` | 6 v 5 t92 → 16 v 14 t172 | Religion, 1 of 5 rivals converted |
//! | `civvis-t7-20261204T102701Z` | 8 v 5 t112 → 13 v 9 t162 | Science 159 v 441 a turn |
//! | `civvis-t7-20261204T221804Z` | 9 v 9 t133 → 16 v 14 t173 | Science 161 v 578 a turn |
//!
//! Five of the seven ended in a rival's victory; the Diplomacy lane, with
//! its favor ballots and point wonders, is what wins T7's Deity games (25 of
//! 26 Deity wins were Diplomatic).
//!
//! On, a Science, Culture or Religion seat retargets to Diplomacy when, on
//! two successive turns:
//!
//! - Diplomatic Victory is enabled;
//! - we lead every living rival major with at least [`DIPLOMATIC_LEAD_FLOOR`]
//!   points. In a field of four or more, Science and Culture may switch
//!   from six points if at least two points clear.
//! - the lane trails: on Science a met rival makes at least
//!   [`RIVAL_SCIENCE_RUN_RATIO`](super::rival_science_run_opens_the_spy_civics::RIVAL_SCIENCE_RUN_RATIO)
//!   times our Science a turn
//!   (`rival_science_run`) and our space race is no further than that
//!   rival's; on Culture or Religion our race reads under
//!   [`LANE_TRAILS_PROGRESS`] percent.
//!
//! The retarget is permanent, like `religion-lane-hands-over`: a seat at 10+
//! points can still win Diplomatically after losing the lead for a session.
//! Domination, Score and Diplomacy targets are never touched. Off, nothing
//! changes.

use super::*;

/// The usual threshold for taking and protecting a Congress lead.
pub(crate) const DIPLOMATIC_LEAD_FLOOR: i64 = 10;

/// A Culture or Religion race under this percentage is not close enough to
/// keep over a Diplomatic lead of half the points.
pub(crate) const LANE_TRAILS_PROGRESS: f64 = 50.0;

impl AdvancedAi {
    /// Our points and the best living rival major's when ours are at least
    /// [`DIPLOMATIC_LEAD_FLOOR`] and strictly above every rival's. `None`
    /// otherwise, or with Diplomatic Victory off.
    pub(super) fn diplomatic_points_lead(g: &Game, pid: usize) -> Option<(i64, i64)> {
        Self::congress_lead(g, pid).filter(|(ours, _)| *ours >= DIPLOMATIC_LEAD_FLOOR)
    }

    fn congress_lead(g: &Game, pid: usize) -> Option<(i64, i64)> {
        if !g.victory_conditions.diplomatic {
            return None;
        }
        let ours = g.players[pid].dvp;
        let best_rival = g
            .players
            .iter()
            .filter(|rival| {
                rival.id != pid
                    && rival.alive
                    && !rival.is_minor
                    && !rival.is_barbarian
                    && !g.same_team(pid, rival.id)
            })
            .map(|rival| rival.dvp)
            .max()
            .unwrap_or(0);
        (ours > best_rival).then_some((ours, best_rival))
    }

    // In 055216Z and 172554Z the Science seat led 6 to 2 on
    // turn 92 but did not reach ten points for forty more turns.
    // Both lost to Science, on eighteen and sixteen points respectively.
    // Keep the existing threshold for abandoning a conversion campaign
    // and for reconsidering a Diplomatic plan already in progress.
    fn congress_lead_for_switch(g: &Game, pid: usize, target: VictoryTarget) -> Option<(i64, i64)> {
        let (ours, next) = Self::congress_lead(g, pid)?;
        if ours >= DIPLOMATIC_LEAD_FLOOR {
            return Some((ours, next));
        }
        (ours >= 6
            && ours - next >= 2
            && matches!(target, VictoryTarget::Science | VictoryTarget::Culture)
            && g.players
                .iter()
                .filter(|p| p.alive && !p.is_minor && !p.is_barbarian && !p.is_free_city)
                .take(4)
                .count()
                == 4)
            .then_some((ours, next))
    }

    /// Whether `target` trails the field. See the module.
    pub(super) fn lane_trails_the_field(g: &Game, pid: usize, target: VictoryTarget) -> bool {
        let leading = g
            .players
            .iter()
            .filter(|player| player.alive && !player.is_minor && !player.is_barbarian)
            .map(|player| g.score(player.id))
            .max()
            .unwrap_or(0);
        match target {
            VictoryTarget::Science => Self::rival_science_run(g, pid).is_some_and(|rival| {
                g.victory_races(pid, leading).science <= g.victory_races(rival, leading).science
            }),
            VictoryTarget::Culture => g.victory_races(pid, leading).culture < LANE_TRAILS_PROGRESS,
            VictoryTarget::Religion => {
                g.victory_races(pid, leading).religious < LANE_TRAILS_PROGRESS
            }
            VictoryTarget::Diplomacy | VictoryTarget::Domination | VictoryTarget::Score => false,
        }
    }

    /// See the module. Runs once a turn, before the turn reads its target.
    /// A no-op with the gene off, on a Domination, Score or Diplomacy target,
    /// or without the lead and a trailing lane.
    pub(super) fn take_the_diplomatic_lead(&mut self, g: &Game, pid: usize) {
        if !self.diplomatic_lead_takes_the_lane {
            return;
        }
        let Some(target) = self.victory_target.filter(|target| {
            matches!(
                target,
                VictoryTarget::Science | VictoryTarget::Culture | VictoryTarget::Religion
            )
        }) else {
            return;
        };
        let Some((ours, best_rival)) = Self::congress_lead_for_switch(g, pid, target)
            .filter(|_| Self::lane_trails_the_field(g, pid, target))
        else {
            self.diplomatic_lead_since = None;
            return;
        };
        // The retarget is permanent, so one frame's reading cannot make it.
        let first_read = *self.diplomatic_lead_since.get_or_insert(g.turn);
        if g.turn <= first_read {
            return;
        }
        think!(self.journal(), Strategy, Strategy,
               "Taking the Diplomatic lane from {}", target.as_str();
               "diplomatic-lead-takes-the-lane: {ours} Diplomatic Victory Points against the next rival's {best_rival}, and the {} lane trails the field",
               target.as_str());
        // Read by `handed-lane-keeps-the-competition`
        // (`advanced/diplo_competition_claim.rs`); nothing else reads it.
        self.took_the_diplomatic_lane = true;
        self.retarget(VictoryTarget::Diplomacy);
    }
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod early_tests;
