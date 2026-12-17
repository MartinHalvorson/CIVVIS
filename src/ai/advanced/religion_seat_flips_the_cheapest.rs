//! `religion-seat-flips-the-cheapest`: a Religion-target founder's spreaders
//! go first where a charge buys the most of the victory.
//!
//! A Religious victory counts each major's cities once, however large they
//! are: it asks for a strict majority of cities in every living major. The
//! shipped target score pays `pop x 12` and `capital x 18`, so the corps walks
//! to the largest cities, which hold the most followers to convert, and it
//! does not read how near any civilization is to its majority.
//!
//! With the gene on, for a foreign city this seat's spreader may target:
//! - the shipped population and capital terms are taken back and a small city
//!   is preferred;
//! - a city with no majority religion is preferred, since only atheist
//!   pressure holds it;
//! - the civilization with the fewest cities still to convert comes first, so
//!   a majority lands sooner and its cities start pressing on their neighbours.
//!
//! City counts prefer the host's public figure, because the board holds only
//! the cities this seat has seen.
//!
//! Off, for a seat aiming elsewhere, or for a city of ours, nothing changes.

use super::*;

impl AdvancedAi {}

#[cfg(test)]
mod tests;
