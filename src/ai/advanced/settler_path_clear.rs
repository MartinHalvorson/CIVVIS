//! `settler-marches-alone-when-clear`: an opening Settler stops waiting for
//! its guard while no hostile can come near its road.
//!
//! The guard holds in `stacked_escort_pace` ("Settler waits for its guard",
//! "Settler falls back toward its guard") and in the civilian step ("Settler
//! waits with the guard it just called") exist because an unstacked civilian
//! is captured by any hostile that walks onto it. They hold whether or not a
//! hostile is anywhere near: a guard two tiles behind on empty ground keeps
//! the Settler parked.
//!
//! Live October 9-11 openings (Emperor and the first Immortal games): the
//! Settler took a median 5 turns at Immortal (4 at Emperor) to found 4 tiles
//! from its birth, where a three-move unit needs about 2; the last 39 games
//! logged 419 "Settler waits for its guard" turns before t80, about 10 a game.
//! Settlers captured by t60 had become rare (1 of 7 Immortal games, 4 of 50
//! Emperor). Our city count at t60 sets the production ratio at t50 against
//! the second rival: 0.27 with three cities or fewer, 0.37 with four, 0.49
//! with five, 0.53 with six or more.
//!
//! Under the gene, up to live turn [`SETTLER_ALONE_LAST_TURN`], those holds
//! give way when nothing hostile can reach the road: no visible military unit
//! of a civilization at war with us, no barbarian unit and no known barbarian
//! camp (nor ground that took a settler) within [`SETTLER_ALONE_CLEAR_RADIUS`]
//! tiles of any tile of the road to the site, and every tile of the road in
//! sight now (a road into fog keeps
//! the holds, since what is unseen there is not known to be absent). The
//! guard stays assigned and keeps following. Off: unchanged.

use super::*;

impl AdvancedAi {}

#[cfg(test)]
mod tests;
