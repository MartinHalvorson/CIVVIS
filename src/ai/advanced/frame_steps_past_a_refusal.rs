//! The simulated seat's frames run past a refused order, as the live bridge
//! sends every logged order (2026-12-13 on the last frame, first shipped as the
//! opt-in gene `frame-steps-past-a-refusal` and made unconditional on the
//! operator's order that the simulator reflect live games; 2026-12-22 on every
//! frame).
//!
//! The observed seat plans its turn on a decision view and the frame
//! executor (`ai::player::take_turn`) carries the logged orders to the board.
//! A refused ordinary order used to stop the frame, and the turn was planned
//! again, up to `REPLAN_FRAMES` times. The replan does not remember a refused
//! unit order, so it re-issued the same one first, and every frame stopped
//! there. On the last frame nothing replanned: every order behind the refusal
//! was dropped.
//!
//! Deity-proxy replays (2026-12-13, seeds 2026121290007, …017 and …262 on
//! the live science genome) froze most of our army for runs of five to ten
//! war turns. In …007, from t121 to t128, 19-22 of 27-28 soldiers ended each
//! turn where they started; every last frame had stopped at "ordinary refused
//! after 0: TradeRoute { unit: 1000, city: 53 }", a trader's route the board
//! refused every turn. In the other two the first refusal was a MoveTo, an
//! UpgradeUnit or a TradeRoute.
//!
//! The frames before the last kept stopping until 2026-12-22. That lost no
//! orders, because the replan gave them again, but it planned the army twice:
//! on six standard games a replan that followed such a refusal had 18 units
//! left to move where the others had 5 to 11, and those replans were 12% of
//! all the time spent planning.
//!
//! The finishing volley runs first, and one that landed is observed before
//! anything moves, while a frame is left. Then each ordinary order runs
//! through the executor's own per-order step; a refusal that would have
//! stopped the frame is skipped, journalled, and still re-opens the turn. A
//! refused deal or economic order, which never stopped a frame, is neither
//! (the first version journalled those too: 123 of 185 journalled frames in
//! the A/B and fires games began with a refused `Trade` or `ProposeDeal`).

use super::*;

impl AdvancedAi {
    /// Journal the orders a frame stepped past. Nothing when none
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
            "The frame stepped past {} refused order(s) and ran the rest", stepped.len();
            "frame-steps-past-a-refusal: first {:?}; {} unit(s) of ours on the board",
            first, units);
    }
}
