//! `frame-steps-past-a-refusal`: the turn's last frame runs past a refused
//! order.
//!
//! The observed seat plans its turn on a decision view and the frame
//! executor (`ai::player::take_turn`) carries the logged orders to the board.
//! A refused ordinary order stops the frame and the turn is planned again,
//! up to `REPLAN_FRAMES` times. The replan does not remember a refused unit
//! order, so it re-issues the same one first, and every frame stops there.
//! On the last frame nothing replans: every order behind the refusal was
//! dropped.
//!
//! Deity-proxy replays (2026-12-13, seeds 2026121290007, …017 and …262 on
//! the live science genome) froze most of our army for runs of five to ten
//! war turns. In …007, from t121 to t128, 19-22 of 27-28 soldiers ended each
//! turn where they started; every last frame had stopped at "ordinary refused
//! after 0: TradeRoute { unit: 1000, city: 53 }", a trader's route the board
//! refused every turn. In the other two the first refusal was a MoveTo, an
//! UpgradeUnit or a TradeRoute.
//!
//! With the gene on, the last frame's finishing volley runs as before and
//! then each ordinary order runs through the executor's own per-order step; a
//! refusal that would have stopped the frame is skipped and journalled. A
//! refused deal or economic order, which never stopped a frame, is neither
//! (the first version journalled those too: 123 of 185 journalled frames in
//! the A/B and fires games began with a refused `Trade` or `ProposeDeal`).
//! Earlier frames are unchanged, and so is every frame with the gene off.

use super::*;

impl AdvancedAi {
    /// Whether `frame-steps-past-a-refusal` is on, for the observed seat's
    /// frame executor (`ai/player.rs`).
    pub(crate) fn frame_steps_past_a_refusal_on(&self) -> bool {
        self.frame_steps_past_a_refusal
    }

    /// Journal the orders the last frame stepped past. Nothing when none
    /// was refused.
    pub(crate) fn note_frame_steps_past_a_refusal(
        &self,
        g: &Game,
        pid: usize,
        stepped: &[&Action],
    ) {
        let Some(first) = stepped.first() else {
            return;
        };
        let units = g.player_unit_ids(pid).len();
        think!(self.journal(), Military, Decision,
            "The last frame stepped past {} refused order(s) that stop a frame and ran the rest", stepped.len();
            "frame-steps-past-a-refusal: first {:?}; {} unit(s) of ours on the board",
            first, units);
    }
}
