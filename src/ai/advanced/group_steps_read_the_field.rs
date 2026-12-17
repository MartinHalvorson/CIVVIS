//! `group-steps-read-the-field`: the group step (`coordinated_tactical_step`
//! in `tactics.rs`) prices an approach tile by the battle planner's danger
//! field as well as by `BasicAi::projected_counter_damage`, and takes the
//! larger.
//!
//! `projected_counter_damage` gives every visible hostile one approach step
//! before its blow (`attack range + 1`, none for siege). A unit with more
//! movement than that, or any aircraft, reaches tiles it does not count. The
//! danger field (`battle_planner::DangerField`) floods each hostile's full
//! movement and reads aircraft by their operation range, and prices each
//! blow with the engine's own pair functions.
//!
//! Live Lv 8 Deity Korea, 2026-11-05: of 90 full-health units of ours killed
//! in an enemy phase across the anvil-spares-the-one-blow carriers, 50 had
//! moved that turn in the field and 52 of the 90 have no journal line naming
//! the move, the group step's signature. Their killers were Line Infantry,
//! Modern Armor, Jet Fighters, Musketmen and Machine Guns: units the
//! one-step forecast under-reaches.
//!
//! With the gene on, the three danger-memory checks of the group step read
//! the larger of the two estimates; the rule they feed
//! (`remember_dangerous_approach`: retreat when the damage would cross the
//! withdrawal floor) is unchanged. One field serves a frame: it is rebuilt
//! only when the visible hostile units at war change (identity, tile or
//! health). Off, the group step reads the one-step forecast alone.

use super::*;

impl AdvancedAi {}

#[cfg(test)]
mod tests;
