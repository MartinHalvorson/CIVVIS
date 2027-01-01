//! `attack-goes-once-a-turn`: a melee ATTACK the seat sent in one frame of a
//! host turn is not sent again, for the same unit at the same plot, in a later
//! frame of that turn.
//!
//! A melee ATTACK goes to the host as a move with the attack modifier (the
//! stock UI's own request: `Base/Assets/UI/Civ6Common.lua`:152
//! `tParameters[UnitOperationTypes.PARAM_MODIFIERS] =
//! UnitOperationMoveModifiers.ATTACK +
//! UnitOperationMoveModifiers.MOVE_IGNORE_UNEXPLORED_DESTINATION;`, then :163
//! `UnitManager.RequestOperation(kUnit, UnitOperationTypes.MOVE_TO,
//! tParameters);`). Every strike the mod issues opens the turn's next frame
//! (`CivvisFrames.why`, `strikes > 0`), and that frame's board is read before
//! the fight has resolved: the attacker still stands `operation` or `awake`
//! with its movement and `attacks_remaining` 1, the target unharmed. The
//! decider re-derives the same ATTACK from that board, which is again a
//! strike, which opens another frame, up to the frame cap.
//!
//! **Why (every CIVVIS hotseat seat-game in `~/civvis-civ6-runs/hotseat/`,
//! 2026-11-28; `findings/orders-audit.md`, family 1).** Of 390 (turn, attacker,
//! target) ATTACKs, 224 were sent in two to five frames of their turn. Not one
//! of those re-sends produced a second fight or the only fight: a group has
//! one recorded `combat` at most (176 one, 48 none), the first send was never
//! refused at issue, and where a fight was recorded it came after the last
//! send in 146 of 175 groups, the first request's fight arriving after the
//! decider's frames. The re-sends were refused (`move_refused
//! can_start=false`, `order_refused ATTACK`) or did nothing, and were graded
//! `attacker_unproven`: 132 of the 164 failed ATTACK verdicts, which the
//! refusal memory counts toward withholding that ATTACK for ten turns. 187 of
//! the 787 strike frames were opened only by re-sent ATTACKs, 161 of them with
//! no revealed ground to open them otherwise: frames the person waits through.
//! Current main, `open3-fortify` seat p2 turn 27: Warrior 393218 sent `ATTACK
//! (59,13)` in frames 0, 1 and 2 (`decisions.jsonl`:52-54), stood `operation`
//! with its whole movement on both later boards, both re-sends refused.
//!
//! One attack a turn is the rule (`Base/Assets/Gameplay/Data/
//! GlobalParameters.xml`:184 `<Replace Name="COMBAT_MAX_NUM_ATTACKS"
//! Value="1" />`); a second comes only from a promotion's
//! `MODIFIER_UNIT_ADJUST_NUM_ATTACKS` (`UnitPromotions.xml`:1084-1085
//! `ELITE_GUARD_ADDITIONAL_ATTACK`).
//!
//! **The rule.** Each frame after the first, after every other filter, an
//! ATTACK whose unit and target plot an earlier frame of the same host turn
//! already sent is dropped, unless the frame's board shows that unit with more
//! than one attack left (`attacks_remaining`); the reply names it
//! (`attack_sent_this_turn=`). A different target, another unit at the same
//! target, a RANGE_ATTACK and every other order are left alone. The memory
//! keeps the frame of each first send, so a frame the mod asks twice is not
//! taken for a later one. A new host turn starts the memory again. Off,
//! nothing is read or kept.
//!
//! A queued ATTACK that the host explicitly discarded before dispatch is
//! not a strike. See [`arrival`] for the narrow proof on a fresh board.
//!
//! The same memory, for another unit verb that names its plot, is
//! `keep_once_of`: `purchases-and-founds-go-once-a-turn` keeps a second one
//! for FOUND_CITY (`purchases_and_founds_once_a_turn`).

use super::*;

#[path = "attack_once_a_turn/arrival.rs"]
mod arrival;

/// What a sent unit order is remembered by: the host unit and the plot the
/// order names (the plot an ATTACK struck, the site a FOUND_CITY founds on).
type StrikeKey = (i64, (i32, i32));

/// The host canceled a ship's shot before it reached its firing position.
/// Keep the receipt separate from the melee attack keys.
#[derive(Clone)]
pub(super) struct StalledShot {
    turn: u32,
    unit: i64,
    at: (i32, i32),
    want: (i32, i32),
    target: (i32, i32),
}

impl HostMoveRefusals {
    /// The first walk can reveal the coast and the shot can still land.
    /// But the submarine on turn 183 stopped two steps short. Reissuing
    /// both rows from the same square got no path. Its supposed firing
    /// position was still unexplored and turned out to be tundra.
    pub(super) fn hold_uncharted_retries(
        &self,
        orders: &mut Vec<Order>,
        state: &mirror::StateSnapshot,
        map: &mirror::Snapshot,
        distance: impl Fn((i32, i32), (i32, i32)) -> i32,
    ) -> usize {
        let mut held = 0;
        for shot in &self.stalled_shots {
            if shot.turn != state.turn
                || !state.seat.order_queue
                || map.is_revealed(shot.want)
                || !map.is_revealed(shot.at)
                || !map.is_revealed(shot.target)
            {
                continue;
            }
            let Some(here) = own_unit(state, shot.unit) else {
                continue;
            };
            if (here.x, here.y) != shot.at
                || here.attacks_remaining != Some(1)
                || here
                    .range
                    .is_none_or(|range| range <= 0 || distance(shot.at, shot.target) <= range)
            {
                continue;
            }
            // Match exactly this pair. A different approach, a new target
            // or a shot without a walk is a new plan.
            let ours = |o: &Order| o.kind == "unit" && o.subject == Some(shot.unit);
            let mut sequence = orders.iter().filter(|o| ours(o));
            if sequence.next().and_then(|o| strike_key(o, "MOVE_TO"))
                == Some((shot.unit, shot.want))
                && sequence.next().and_then(|o| strike_key(o, "RANGE_ATTACK"))
                    == Some((shot.unit, shot.target))
                && sequence.next().is_none()
            {
                orders.retain(|o| !ours(o));
                held += 1;
            }
        }
        held
    }
}

/// The key `order` is remembered by when it is a `verb` unit order, or `None`
/// for an order this rule leaves alone.
fn strike_key(order: &Order, verb: &str) -> Option<StrikeKey> {
    if order.kind != "unit" || order.verb.as_deref() != Some(verb) {
        return None;
    }
    Some((order.subject?, order.pos?))
}

/// The orders of one unit verb sent so far in one host turn, each with the
/// frame that first sent it: the ATTACKs, or (a second memory) the
/// FOUND_CITYs. One memory holds one verb.
#[derive(Clone, Default)]
pub(super) struct Attacks {
    turn: Option<u32>,
    sent: std::collections::BTreeMap<StrikeKey, u32>,
}

impl Attacks {
    /// Drop from `orders` every ATTACK that an earlier frame of host turn
    /// `turn` already sent for the same unit at the same plot, unless
    /// `attacks_left` says that unit has more than one attack left; then
    /// remember the ATTACKs this frame sends. Returns one `unit@x,y` per
    /// dropped order.
    pub(super) fn keep_once(
        &mut self,
        orders: &mut Vec<Order>,
        turn: u32,
        frame: u32,
        attacks_left: impl Fn(i64) -> Option<i32>,
    ) -> Vec<String> {
        self.keep_once_of("ATTACK", orders, turn, frame, |unit| {
            attacks_left(unit).is_some_and(|left| left > 1)
        })
    }

    /// Drop from `orders` every `verb` unit order that an earlier frame of
    /// host turn `turn` already sent for the same unit at the same plot,
    /// unless `may_repeat` says that unit may send it again; then remember
    /// the `verb` orders this frame sends. Returns one `unit@x,y` per dropped
    /// order.
    pub(super) fn keep_once_of(
        &mut self,
        verb: &str,
        orders: &mut Vec<Order>,
        turn: u32,
        frame: u32,
        may_repeat: impl Fn(i64) -> bool,
    ) -> Vec<String> {
        if self.turn != Some(turn) {
            self.turn = Some(turn);
            self.sent.clear();
        }
        let sent = &self.sent;
        let mut dropped = Vec::new();
        orders.retain(|order| match strike_key(order, verb) {
            Some((unit, (x, y)))
                if sent
                    .get(&(unit, (x, y)))
                    .is_some_and(|first| *first < frame)
                    && !may_repeat(unit) =>
            {
                dropped.push(format!("{unit}@{x},{y}"));
                false
            }
            _ => true,
        });
        for key in orders.iter().filter_map(|order| strike_key(order, verb)) {
            self.sent.entry(key).or_insert(frame);
        }
        dropped
    }
}

#[cfg(test)]
#[path = "attack_once_a_turn/tests.rs"]
mod tests;
