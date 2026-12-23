//! `gene_screen --rivals firaxis-faithful|oldguard`: how a calibrated rival
//! chair answers an Aid Request, as the live field does.
//!
//! **Why.** First place in an Aid Request pays two of the twenty Diplomatic
//! points. In 94 finished live requests (189 six-player games with the
//! Diplomatic victory on, 2026-12-12 to 12-23, every opponent), our seat led 64
//! at the last reading:
//!
//! | Request opened, Online turn | Finished | Any rival had scored | We led |
//! |---|---|---|---|
//! | before 115 | 52 | 10 (19%) | 42 |
//! | from 115 | 42 | 19 (45%) | 22 |
//!
//! The rivals that score do it with Send Aid projects, 200 at a time. A
//! calibrated chair plays our own genome, which answers every request and
//! outbids the leader with a gift of Gold on its last three turns
//! (`player/aid.rs`). Five such chairs left our seat 0.04 competition points a
//! game on the calibrated Deity field.
//!
//! **What a chair does.** It never sends the last-minute gift. A share of the
//! requests, drawn per request at the live rates above and the same for every
//! chair, it answers with its projects as before; the others it leaves alone.
//! Our own seat, live play and self-play are untouched.

use super::*;

/// Standard turns after which live rivals answer more requests: 115 on Online.
const ANSWERED_MORE_FROM_STANDARD: u32 = 172;
/// Percent of live requests any rival scored in, opened before that turn.
const ANSWERED_EARLY_PCT: u64 = 19;
/// The same for requests opened from that turn on.
const ANSWERED_LATE_PCT: u64 = 45;
/// Standard turns an Aid Request runs (`Game::NATIVE_COMPETITIONS`).
const REQUEST_STANDARD_TURNS: u32 = 30;

impl AdvancedAi {
    /// Whether this chair sends Aid the way the live field does: no gift of
    /// Gold at the finish line. `false` for every other seat.
    pub(in crate::ai) fn rival_sends_no_gift(&self) -> bool {
        self.rival_answers_aid_as_live
    }

    /// Whether this chair leaves the running Aid Request alone. `false` for
    /// every seat but a calibrated rival chair, and with no request running.
    pub(super) fn rival_leaves_the_request(&self, g: &Game) -> bool {
        static ALL: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
        if !self.rival_answers_aid_as_live
            || *ALL.get_or_init(|| std::env::var_os("CIVVIS_AID_ALL").is_some())
        {
            return false;
        }
        let Some(request) = g
            .competition
            .as_ref()
            .filter(|running| crate::ai::player::aid::is_aid(&running.kind))
        else {
            return false;
        };
        !Self::live_field_answers(
            g.seed,
            request.ends,
            request
                .ends
                .saturating_sub(g.standard_duration(REQUEST_STANDARD_TURNS)),
            g.standard_duration(ANSWERED_MORE_FROM_STANDARD),
        )
    }

    /// The draw for one request, the same for every chair in the game.
    fn live_field_answers(seed: u64, ends: u32, opened: u32, late_from: u32) -> bool {
        let share = if opened < late_from {
            ANSWERED_EARLY_PCT
        } else {
            ANSWERED_LATE_PCT
        };
        // SplitMix64's finalizer over the game and the request.
        let mut draw = seed
            .wrapping_add(u64::from(ends))
            .wrapping_mul(0x9e37_79b9_7f4a_7c15);
        draw = (draw ^ (draw >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        draw = (draw ^ (draw >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        (draw ^ (draw >> 31)) % 100 < share
    }
}

#[cfg(test)]
mod tests;
