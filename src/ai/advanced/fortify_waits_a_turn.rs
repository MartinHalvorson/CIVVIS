//! `fortify-waits-a-turn` (opt-in, live bridge only): no FORTIFY goes to the
//! host for a unit that moved this turn; the unit stands, and fortifies on a
//! later turn it starts standing still. The rule is applied by the order
//! channel (`src/bin/civvis_orders.rs`, after every other filter); this is
//! the switch it reads and the rule itself. A native board has no host and
//! nothing here changes it.
//!
//! **Why (every hotseat seat-game tonight, 2026-11-28).** Of 1,890 FORTIFY
//! orders the CIVVIS seats sent, the 1,282 sent for a unit that a MOVE_TO
//! had moved the same turn took once: one `order_verified`, the rest graded
//! `not_fortified` (the unit read `awake` or `operation` with zero
//! fortify turns at the next turn's opening). The 397 sent for a unit with
//! no MOVE_TO that turn took 371 times (93%). In the owner's second game
//! (`hotseat-20261128T045523Z`) 0 of 65 moved-then-fortified units took. The
//! host never refuses such an order; it starts the operation and never
//! pays it. `BasicAi::fortify_or_stop` ends most unit steps, so any unit
//! whose walk ends with movement left gets a FORTIFY behind its MOVE_TO
//! (111 call sites), and after three such failures the refusal memory
//! withholds every FORTIFY for that unit for ten turns, the stationary ones
//! that would take included. In `confirm-deals-1210Z` seat p1 turn 14 a
//! Warrior already fortified (two turns, +6) walked one plot with a FORTIFY
//! behind the MOVE_TO; the FORTIFY was superseded and its leftover operation
//! held the seat's queue.
//!
//! What the shipped game says (Gathering Storm adds no FORTIFY rows): the
//! operation has no movement column (`Base/Assets/Gameplay/Data/
//! UnitOperations.xml`:78, `<Row OperationType="UNITOPERATION_FORTIFY"
//! Sound="UNIT_FORTIFY" VisibleInUI="true" HoldCycling="false"
//! CategoryInUI="INPLACE" .../>`); the unit panel offers it while the unit
//! has moves left (`Base/Assets/UI/Panels/UnitPanel.lua`:544-545, `-- Only
//! show the operations if the unit has moves left.` / `local isHasMovesLeft =
//! pUnit:GetMovesRemaining() > 0;`); the bonus is three a turn for two turns
//! (`GlobalParameters.xml`:312 `FORTIFY_BONUS_PER_TURN` 3, :314
//! `FORTIFY_TURN_MAX` 2); a moved unit loses it (`AdvisorText.xml`:736, "if
//! the unit is moved it will lose its fortified status and will have to be
//! ordered to fortify again"). Whether a unit that moved this turn may start
//! it is decided in GameCore (`Fortify::CanStart`, in the shipped linker
//! map only), not on disk: the records above are the evidence.
//!
//! **The rule.** In each frame's reply, a FORTIFY is dropped when, in the
//! same reply, a MOVE_TO, SWAP or CAPTURE for the same unit goes ahead of it,
//! or when the frame's board shows the unit short of its turn's movement
//! (the host had walked it, in this frame or an earlier one; read only when
//! the seat trusts `moves`, `Seat::moves_at_turn_start`). The reply names
//! the units (`fortify_after_move_dropped=`). Nothing replaces the order:
//! the mod parks a unit left with movement (`parkReadyUnits`, SKIP_TURN
//! first), and the next turn, standing at its post with its whole movement,
//! the unit's step sends the FORTIFY that takes. A dropped order is never
//! graded, so it no longer feeds the refusal memory. Off, nothing is read.

use super::*;

/// The unit orders that move a unit off its plot.
const MOVES_A_UNIT: &[&str] = &["MOVE_TO", "SWAP", "CAPTURE"];

impl AdvancedAi {
    /// Whether `fortify-waits-a-turn` is on, for the live bridge.
    pub fn fortify_waits_a_turn_enabled(&self) -> bool {
        self.fortify_waits_a_turn
    }

    /// The rule of `fortify-waits-a-turn`: of one reply's unit orders, each
    /// a host unit id and its verb in the order they go to the host, the
    /// positions of the FORTIFYs that cannot take, because an order ahead of
    /// it moves the same unit or `short_of_moves` (units the board shows
    /// short of their turn's movement) names it.
    pub fn fortify_after_a_move(
        orders: &[(i64, &str)],
        short_of_moves: &BTreeSet<i64>,
    ) -> Vec<usize> {
        let mut moving = BTreeSet::new();
        let mut untakeable = Vec::new();
        for (index, (unit, verb)) in orders.iter().enumerate() {
            if MOVES_A_UNIT.contains(verb) {
                moving.insert(*unit);
            } else if *verb == "FORTIFY" && (moving.contains(unit) || short_of_moves.contains(unit))
            {
                untakeable.push(index);
            }
        }
        untakeable
    }
}

#[cfg(test)]
mod tests;
