//! `first-capital-walks-the-one-landmass`: on a map with one landmass,
//! `first-capital-before-the-walls` counts uncharted ground as land when it
//! asks whether a walk reaches the target capital, and the nearest free
//! scout charts the fog on that walk.
//!
//! ## Why
//!
//! Live Deity Macedon, four majors on a Tiny Pangaea at Online speed, game
//! civvis-20261111T040245Z: the first-meeting capital exchange charted
//! Washington on turn 11, 12 tiles from our capital and behind no walls. At
//! every note from turn 12 to turn 62, the last before the turn-63 naming
//! deadline, the opening refused it: "not Washington | 12 tiles from our
//! capital, walls 0: no charted land walk reaches their capital". The
//! exchange reveals the capital and its ring, not the ground between, and
//! nothing sent a unit to chart that ground. The best target the seat saw all
//! game, an unwalled Deity capital twelve tiles out, was refused for the
//! whole window.
//!
//! The charted walk exists because the live mirror reads uncharted ground as
//! default land, so a capital across a strait would otherwise pass. A map
//! that promises one landmass has no such strait between two capitals.
//!
//! ## What the gene changes
//!
//! Only while `first-capital-before-the-walls` plays (the Domination lane,
//! with `early-conquest-opening`) and only on a map script
//! [`map_script_is_one_landmass`] names:
//!
//! 1. **The walk** ([`AdvancedAi::first_capital_walk_is_charted`]) counts an
//!    uncharted tile inside its bound as ground. It tests neither terrain nor
//!    owner there, since we know neither. A charted tile keeps every test
//!    (water, impassable, the borders rule), and the walk still starts at
//!    home, stays within the bound and ends beside the capital, so a charted
//!    sea or mountain range across the way still refuses the capital.
//! 2. **The journal**: when the opening is named on a capital that only such
//!    a walk reaches, one line at naming says how many uncharted tiles the
//!    walk crosses ([`AdvancedAi::first_capital_note_the_landmass_walk`]).
//! 3. **The corridor**: while the opening stands undeclared on that capital
//!    (or, before it is named, while the window is open and the scan would
//!    name it) and no charted walk reaches it, the free scout nearest the
//!    first uncharted tile on the shortest walk heads there
//!    ([`AdvancedAi::first_capital_corridor_goal`]), so the ground the force
//!    will march over is charted before it marches. The capital-hunt
//!    assignment of `find-the-capital` still comes first.
//!
//! On every other map script the strict charted walk stands and the scouts
//! keep their sweep. Off, or without the parent gene, nothing changes.

use super::AdvancedAi;

impl AdvancedAi {}

#[cfg(test)]
mod tests;
