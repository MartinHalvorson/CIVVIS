//! `congress-seat-charts-the-rivals`: with the Diplomatic victory on, a seat
//! keeps its contact hull and takes Cartography sooner until it has met every
//! living major, so its Congress ballot can name each of them.
//!
//! **Why (live T11 Deity, Online, Small Continents, 6 majors, Diplomatic
//! victory on; 17 games of 2026-12-04/05).** Every seat races the Congress:
//! a vote that matches a resolution's result is a Diplomatic Victory point,
//! and the agent joins the predicted winner's side (`CivvisWcJoinCast`,
//! `DvJoinCast`). The ballot offers only majors we have met. Of 56
//! Diplomatic Victory sessions the seat missed the result in 14, and in 10 of
//! those the winner was a rival it had not met (`wc_cast_join.why =
//! "not_offered"`), so the point was out of reach whatever the vote. Two of
//! the losses ended on 19 points with such a miss: civvis-t11-20261205T120625Z
//! and civvis-t11-20261205T171031Z both met the t112 winner at t113, one turn
//! late, and a matched t112 vote is the twentieth point at the t172 session.
//! The seats met their last majors at t92-160, Cartography landed at
//! t73-123, and the contact hull lost its queue: 120625Z laid down its Galley
//! at t100 and lost the head to a bound Granary (t100), a free-slot Campus
//! (t102) and a Library (t112); 010743Z claimed a Caravel at t101, t107, t110
//! and t113 and floated its first ship, a Frigate, at t126, meeting three
//! majors at t123-130. Over the 17 games the journal has about 200 lines of a
//! queue claim going ahead of a hull, 152 of them by the six claims that
//! leave a charting seat's committed hull alone.
//!
//! **What the gene does**, for a seat in a game with the Diplomatic victory
//! on, from [`CHARTING_FROM_STANDARD`] standard turns (turn 40 Online), while
//! a living major is unmet: it is a lane charting seat
//! ([`AdvancedAi::lane_charts_the_water`]), so the charting parts that
//! `religion-seat-charts-the-rivals` gives a Religion founder act for it too.
//! The committed hull keeps its queue head against the other claims
//! ([`AdvancedAi::charting_hull_holds`]); the hull may be laid down at
//! Buttress, a technology early; the first unlinked warship of ours with
//! water to chart is left out of the objective board's pool and the
//! Settler's naval guard; and from
//! [`CONGRESS_CHARTING_RESEARCH_FROM_STANDARD`] standard turns (turn 70
//! Online) each technology on the way to Cartography is worth
//! `CARTOGRAPHY_VALUE` more while the empire touches water. The research
//! credit waits ten Online turns longer than the Domination lane's, so a
//! Science seat's Campus technologies come first. Once every living major is
//! met, nothing changes: a met but unlocated major is on the ballot already.
//! Off, or with the Diplomatic victory off, nothing changes.
//!
//! **Replayed** on 17 captured frames of six of those games (one-shot, each
//! frame from the host's queue): orders differ on 4, all on the hull. In
//! 010743Z at t107 the Harbor claim leaves the committed Caravel alone,
//! where off it takes the head and the Caravel claims it back; in 041353Z at
//! t95, t103 and t105 the seat lays a Galley down at Buttress, 18-28 turns
//! before its Cartography. The research credit moved no frame: a research
//! pick by `rocketry-before-the-landing` (a Science seat far behind) or a
//! defensive pick (castles against a barbarian army) comes first.

use super::domination_charts_every_capital::CHARTING_FROM_STANDARD;
use super::*;

/// Standard turns before Cartography's road is worth more for this seat:
/// turn 70 Online. The live seats knew Cartography at t73-123; the hull is a
/// build and a crossing behind it, and the first Diplomatic Victory session
/// sits at t112.
#[allow(non_snake_case)]
#[inline(always)]
pub(super) fn CONGRESS_CHARTING_RESEARCH_FROM_STANDARD() -> u32 { crate::ai::knobs::u(346, 105) }

impl AdvancedAi {
    /// Whether the gene acts for this seat this turn: on, the Diplomatic
    /// victory on, past [`CHARTING_FROM_STANDARD`], and a living major unmet.
    /// See the module.
    pub(super) fn congress_seat_charts_the_rivals_active(&self, g: &Game, pid: usize) -> bool {
        self.congress_seat_charts_the_rivals
            && g.victory_conditions.diplomatic
            && g.turn >= g.standard_duration(CHARTING_FROM_STANDARD())
            && BasicAi::contact_fleet_missing_majors(g, pid).0 > 0
    }

    /// Whether this seat's Cartography credit has come: the gene acts and
    /// turn [`CONGRESS_CHARTING_RESEARCH_FROM_STANDARD`] has come.
    pub(super) fn congress_seat_charting_research_due(&self, g: &Game, pid: usize) -> bool {
        self.congress_seat_charts_the_rivals_active(g, pid)
            && g.turn >= g.standard_duration(CONGRESS_CHARTING_RESEARCH_FROM_STANDARD())
    }
}

#[cfg(test)]
mod tests;
