//! `capture-waits-on-the-march`: a declared capture whose army is still
//! closing in is not "the objective nobody went to".
//!
//! `capture-go-or-stand-down` stands an objective down once no unit of ours
//! has come within `CAPTURE_PRESENCE_RADIUS` for `CAPTURE_GO_TURNS`
//! readings. Against a front twenty to thirty tiles from home, nobody can
//! arrive in six turns. Live King civvis-20261004T174103Z (game 68), at 3 to
//! 4 times the Netherlands' power, stood down Nijmegen after 6 turns,
//! Maastricht after 14, Amsterdam after 13, Nijmegen after 6, Batavia after
//! 27 and Amsterdam after 6, each time with the army still on the road. Every
//! stand-down re-aimed the march, and a multi-turn replay shows the siege
//! force averaging 0.85 of 9.6 members within five tiles from turn 112 to
//! 201. G68 took nothing in that war.

use super::AdvancedAi;

/// Standard turns a march may go without bringing our nearest land soldier
/// closer to the objective before the ledger counts the turn as forgotten.
pub(super) const CAPTURE_MARCH_PATIENCE: u32 = 3;

impl AdvancedAi {}
