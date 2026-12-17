//! `outgrown-army-holds-the-claims`: when the buildup reading of
//! `near-rival-deterrence-holds-late-2` sees a near neighbour at peace
//! outgrowing our army, the seat answers it. Until now nothing did.
//! While that buildup latch holds for a met major at peace with a city within
//! `DETERRENCE_NEAR_TILES` of ours, and our power is below
//! [`LATE_DETERRENCE_RATIO`] of its power (the "alarm"):
//!
//! 1. **The claims stand aside.** The economy's idle-queue claims (Granary,
//!    Trader, backlog Builder, Campus and its buildings, Commercial Hub,
//!    Monuments, Aqueduct, ...) skip this production pass, exactly as under
//!    `threatened-war-holds-the-claims`, so idle queues reach the routine
//!    scorer and the deterrent. The Settler floor, the holdable-land Settler,
//!    Walls and the defensive writers still run.
//! 2. **Their holds stop sparing a city from the deterrent.** In
//!    `deterrence_spares_the_city`, the claim holds (Granary, Aqueduct,
//!    Neighbourhood, Industrial Zone, Factory, Campus building, Campus and
//!    Library, the Domination Monument, the Culture build, the first Seowon)
//!    no longer keep a city's queue. A threatened city, the early Settler
//!    floor, Walls, wonders, invested districts and a nearly built item
//!    still do.
//! 3. **The deterrent reaches the seat.** The opening deterrent opens with
//!    the alarm before its live turn 30 window. Past the window, the
//!    buildup-only late deterrent (and its Gold upgrades and Walls) runs on a
//!    Domination seat too. Version 1 of the late gene (on any standing gap)
//!    still leaves a Domination seat alone.
//! 4. **More units at once.** Up to half our cities (at least
//!    `DETERRENCE_MAX_QUEUED`) may train the deterrent together.
//!
//! The gene turns on the buildup reading itself, so it does not depend on
//! `near-rival-deterrence-holds-late-2` being on. With version 1 of the late
//! gene on, the late claim answers every gap as before and only steps 1, 2
//! and 4 apply (the buildup latch is still read for the alarm).
//!
//! **Why (tourney, 10 of the last 40 reviewed games on 2026-12-05, mistake
//! `army-far-below-deity-neighbor-before-war`).** These games came after
//! `near-rival-deterrence-holds-late-2` was armed (2026-12-05T00:19Z). Its
//! journal line ran in all eight games checked, and in six of them it read
//! the buildup before the neighbour declared. Nothing acted on it:
//!
//! - civvis-t11-20261205T102836Z (Deity duel, Domination): "Phoenicia is
//!   outgrowing our army" at t25 (175 -> 237 against 49 -> 59) and t48
//!   (376 -> 452 against 96 -> 102). `near-rival-deterrence` never fired,
//!   and Campus, Library, Granary and Commercial Hub claims held the
//!   queues. Phoenicia declared at t79 at 109 against 989. No city was taken
//!   all game, and Phoenicia won by conquest.
//! - civvis-t11-20261205T083800Z (Deity duel, Domination): the buildup was
//!   read at t36 (228 -> 305 against 82 -> 83). Granary, Campus, Library and
//!   Monument claims went "ahead of a routine archer / warrior / horseman".
//!   The first deterrent came at t71. Maya declared at t80 at 262 against
//!   457 and won by conquest at t85.
//! - civvis-t11-20261205T061726Z (t46 read, Khmer declared t52, conquest
//!   t124), civvis-t11-20261205T105221Z (t58 read, Zulu declared t60),
//!   civvis-t11-20261205T110703Z (t21 read, before the window, China declared
//!   t27), civvis-t11-20261205T110849Z (Russia declared t115, Győr and Pest
//!   fell t118-t122).
//!
//! Seven of the eight were Domination seats, and
//! `near-rival-deterrence-holds-late` never runs on a Domination seat past
//! the window ("whose army has its own plan"). That plan holds the grand
//! strategy at "expansion" through the first half. In
//! civvis-t11-20261205T110849Z our power fell from 349 at t81 to 147 at t106
//! at peace, then Russia declared.
//!
//! Off: nothing changes. Grep the journal for `outgrown-army-holds-the-claims:`.

use super::*;

impl AdvancedAi {}

#[cfg(test)]
mod tests;
