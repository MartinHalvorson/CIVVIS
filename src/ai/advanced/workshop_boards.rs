//! What only the Workshop mod's planner asks of this agent.
//!
//! It is here and not in `advanced.rs` because of what a build switch costs. A
//! file that holds one runs `wasm-qualify` on every pull request that touches it,
//! 14 to 21 minutes of a runner: the Workshop's planner is built and seven
//! recorded games are played on it. `advanced.rs` is the busiest file of the
//! repository and held this one function.

/// Free what the settling sites of the last board were priced with, and its
/// routing regions. For a caller whose next board is a new one, as in the
/// Workshop mod.
#[cfg(feature = "embedded-orders")]
pub fn forget() {
    super::settling::forget_boards();
    super::settlement_value::forget_boards();
    crate::game::pathfinding::forget_boards();
}
