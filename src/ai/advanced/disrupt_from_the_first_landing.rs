//! `disrupt-from-the-first-landing`: `disrupt-waits-for-the-match-point`'s
//! broad hold ends once the space racer has landed its first project, not its
//! third. Disrupt Rocketry is then offered to our Spies in the racer's cities
//! through its Moon and Mars builds, from the same stage
//! `disrupt-before-the-sources` already reads (`DISRUPT_FROM_STAGES`).
//!
//! ## Why (live T11/T12 Lv 8 Deity six-player games launched 2026-12-05..07)
//!
//! The host reports every one of our operations as a `spy_mission_result`
//! event (`succeeded`, `district_pillaged`, `spy_lost`, `target_player`).
//! Of our 214 Disrupt Rocketry operations, 128 pillaged the Spaceport (60%)
//! and 68 lost the Spy (32%).
//!
//! A pillaged pad delays the racer's next project. Each rival's projects were
//! read from the state rows as the turns its count of landed projects rose.
//! A raw comparison overstates the delay: a long gap is more likely to hold a
//! pillage. So each pillaged gap's residual (turns from its first pillage to
//! the next landing) is set against the median residual of the clean gaps of
//! the same stage still open after the same number of turns:
//!
//! - Satellite to Moon: +6 turns at the median (+6.8 mean), longer in 9 of 12.
//! - Moon to Mars: +1 at the median (+4.5 mean), longer in 12 of 21.
//! - Mars to the Exoplanet Expedition: +4 at the median (+4.1 mean), longer
//!   in 14 of 21.
//!
//! That contradicts the match point's reading ("no disruption visibly
//! delayed a winner"). Its hold also runs into the racer's fastest stage.
//! Science took 69 of our 93 six-player Deity losses; in the 26 still on disk
//! the winner landed its third project a median of 6 turns before the
//! expedition launched (0 to 21). In
//! `civvis-t12-20261206T062517Z` America landed Mars and the expedition on
//! the same turn (t163); from t110 our Spies in its cities ran 24 Listening
//! Posts and 6 Gain Sources there and no Disrupt. Across the 26 losses, while
//! the winner had landed one or two projects, Spies in its cities ran 59
//! Listening Posts and 31 Gain Sources against 23 Disrupts; once it had landed
//! three, 54 Disrupts against 13 other operations.
//!
//! The first project stays the floor. Before any launch,
//! `disrupt-before-the-sources`' 12-game Immortal probe of the ungated rule
//! read win -17.5 pp, and these games carry no measurement there.
//!
//! ## What the gene does
//!
//! With `disrupt-waits-for-the-match-point` on, its broad hold and the stage
//! `disrupt-before-the-sources` waits for read [`DISRUPT_FROM_STAGES`] (one
//! landed project) instead of `MATCH_POINT_STAGES` (three). The match point's
//! narrower holds stay as they are: a native long shot still waits for Mars,
//! and a prepared Spy's early opening is unchanged. Disrupt Rocketry still
//! has to be offered, and `disrupt-waits-for-the-sources` still runs a sure
//! Gain Sources first while the quote is below 0.7.
//!
//! Journal: "disrupt-from-the-first-landing:".
//!
//! With `disrupt-waits-for-the-match-point` off, or with this gene off,
//! nothing changes.

use super::disrupt_before_the_sources::DISRUPT_FROM_STAGES;
use super::disrupt_waits_for_the_match_point::MATCH_POINT_STAGES;
use super::*;

impl AdvancedAi {
    /// Whether `disrupt-from-the-first-landing` is active on `g`: explicitly
    /// armed, or auto-armed on large No-Barbarians planning boards.
    pub(super) fn disrupt_from_the_first_landing_active(&self, g: &Game) -> bool {
        self.disrupt_from_the_first_landing || self.large_no_barbarians_planning_game(g)
    }

    /// The racer stages before which the match point's broad hold keeps
    /// Disrupt Rocketry from our Spies: [`MATCH_POINT_STAGES`], or
    /// [`DISRUPT_FROM_STAGES`] under `disrupt-from-the-first-landing`.
    #[cfg_attr(not(test), allow(dead_code))]
    pub(super) fn match_point_stages(&self) -> usize {
        if self.disrupt_from_the_first_landing {
            DISRUPT_FROM_STAGES
        } else {
            MATCH_POINT_STAGES
        }
    }

    /// Board-aware counterpart of [`Self::match_point_stages`] that auto-arms
    /// first-landing disruption on large No-Barbarians planning boards.
    pub(super) fn match_point_stages_on(&self, g: &Game) -> usize {
        if self.disrupt_from_the_first_landing_active(g) {
            DISRUPT_FROM_STAGES
        } else {
            MATCH_POINT_STAGES
        }
    }

    /// `disrupt-from-the-first-landing`: journal a Spy whose Disrupt Rocketry
    /// this gene alone releases. It stands in the city of a racer that has
    /// landed at least one project but fewer than three, with the match point
    /// on and the disruption in `legal`.
    pub(super) fn journal_first_landing_release(&self, g: &Game, spy: u32, legal: &[Action]) {
        if !self.disrupt_from_the_first_landing_active(g) || !self.disrupt_waits_for_the_match_point
        {
            return;
        }
        let Some(city) = g
            .spies
            .get(&spy)
            .and_then(|agent| agent.city)
            .and_then(|city| g.cities.get(&city))
        else {
            return;
        };
        let landed = Self::science_denial_stages(g, city.owner);
        if !(DISRUPT_FROM_STAGES..MATCH_POINT_STAGES).contains(&landed)
            || !legal.iter().any(|action| {
                matches!(action, Action::SpyMission { spy: id, mission, .. }
                    if *id == spy && mission == "disrupt_rocketry")
            })
        {
            return;
        }
        think!(self.journal(), Military, Detail,
               "Disrupt Rocketry is open in {}'s {}", g.players[city.owner].civ, city.name;
               "disrupt-from-the-first-landing: {} has landed {landed} space project(s); \
                a pillaged pad delayed its next project by a median 1 to 6 turns in \
                our Deity games, so the Spy need not wait for the third",
               g.players[city.owner].civ;
               city.pos);
    }
}
