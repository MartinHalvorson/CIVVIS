//! `land-recon-before-the-first-capital`: give the missing land recon arm an
//! idle queue before economy claims while an early Domination opening lacks
//! a reachable capital. The existing arm still decides how many scouts are
//! missing, counts queued scouts and chooses the fastest safe idle city.
//!
//! Native Macedon runs 20261111T031847Z, 033227Z and 034202Z saw their first
//! rival major original capital at turns 97, never by 150, and 135. None
//! supplied the opening a capital before its Online turn-63 naming deadline.
//! The first run owned one Scout through turns 20, 40 and 60 even though the
//! existing recon arm asks for two once the second city exists. Its late claim
//! follows Campus, housing, industry and other economy reservations.
//!
//! This moves one existing claim earlier and keeps it through ordinary
//! production rescoring; otherwise a fresh Scout can become a Campus in the
//! same turn. It does not add a new scout quota,
//! replace a working queue or read an unobserved enemy city. The opening book,
//! first two cities, defense, war economy and a reachable capital keep priority.

use super::*;

impl AdvancedAi {}

#[cfg(test)]
mod tests;
