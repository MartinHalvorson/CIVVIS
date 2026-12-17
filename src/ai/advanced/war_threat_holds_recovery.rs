//! `war-threat-holds-recovery`: a city threatened in the last few turns of a
//! major war still holds the plan in Recovery.
//!
//! Shipped, `assess` reads two Recovery arms during a war: the power gap
//! (our army under four fifths of the strongest opponent's) and a threatened
//! city. `bounded-recovery` releases the power-gap arm once the war is
//! `RECOVERY_POSTURE_LIMIT` standard turns old, which is 12 turns on Online
//! speed. From then on only a city threatened in THIS assessment holds the
//! posture, and `threatened_city` reads the visible hostiles near our cities:
//! an attacking stack steps out of sight, or pulls back to heal, and the next
//! assessment hands the plan to the lane; it steps back in and the plan
//! returns to Recovery. The Builders, claims, muster and peace that read the
//! plan swing with it.
//!
//! The Indefinite Benchmarking Tourney's reviewer named it in 4 of 40 Lv 8
//! games on 2026-11-27 (`grand-strategy-flips-to-religion-during-losing-war`):
//! - 100321Z: war with Korea from t76; Religion and Recovery alternate from
//!   t87 to t149, three times on t92 alone, at power 210 against 956;
//! - 123004Z: 11 flips from t59 to t68 (237 against 401), back at t136-t139
//!   (272 against 963) after the capital and Nicomedia fell;
//! - 151254Z: 18 changes from t130 to t161 at 375-438 against 706-1924; each
//!   Recovery turn logs "is under threat", each Religion turn does not;
//! - 163940Z: t140-t174 at 581-729 against 2203-3393 while five cities fell.
//!
//! With the gene on, a city threatened on any turn of the current major war
//! keeps counting as threatened for [`WAR_THREAT_HOLD_TURNS`] standard turns
//! (5 on Online). The `recovery-needs-the-deficit` gate still applies to it,
//! so an army twice the opponent's still leaves Recovery. Peace forgets the
//! threat. A war whose threats stop for the window releases the plan exactly
//! as before. Off, nothing moves.

use super::*;

impl AdvancedAi {}

#[cfg(test)]
mod tests;
