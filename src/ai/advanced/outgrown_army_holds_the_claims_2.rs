//! `outgrown-army-holds-the-claims-2`: version 2 of
//! `outgrown-army-holds-the-claims`. Everything version 1 does, plus the
//! alarm (and the deterrent it opens) also reaches a neighbour whose cities
//! we cannot see within ten tiles. A met major at peace that out-guns us
//! [`OUTGROWN_HIDDEN_RATIO`] times or more, and whose buildup latch holds,
//! counts as near when either:
//!
//! - one of its known cities stands within [`OUTGROWN_FAR_CITY_TILES`] of
//!   one of ours, or
//! - one of its land soldiers was seen within [`OUTGROWN_DOOR_TILES`] of one
//!   of our cities in the buildup latch's span (a sighting memory, so the
//!   reading survives the soldier stepping back into the fog).
//!
//! Version 1's own test (a known city within `DETERRENCE_NEAR_TILES`) still
//! counts as before at any ratio below 0.8. Under such an alarm the
//! deterrent (`near-rival-deterrence`, and its late claim) may also name
//! that neighbour, so the idle queues the claims leave go to a defender
//! against the rival that is actually coming.
//!
//! **Why (tourney, 8 of the last 40 reviewed games on 2026-12-11, mistake
//! `early-cities-lost-to-rush`).** Version 1 was on in all four 2026-12-11
//! Lv 8 games checked and read the buildup 4-20 turns before the war, yet
//! its alarm fired in only one of them, because the neighbour test needs a
//! KNOWN rival city within ten tiles:
//!
//! - civvis-t11-20261211T003041Z (Greece, Deity 6P): "Japan is outgrowing
//!   our army" at t28 (221 against 32). No Japanese city was known at any
//!   turn before the war (the state's rival city list was empty), but
//!   Japanese soldiers stood 1-4 tiles from our cities from t34. Japan
//!   declared at t39 at 4.8x; Mycenae (t41) and Pharsalos (t46) fell
//!   unwalled. The cities built Settlers, Monuments, Granaries and an
//!   Acropolis in t28-t39, "ahead of archer" twice, and no deterrent came
//!   until t49.
//! - civvis-t11-20261211T042110Z (Mali, Deity duel): Babylon read at t25
//!   (237 against 61); its nearest known city stood 12 tiles from ours
//!   until t38, its soldiers 2-4 tiles off. The first deterrent came at t38,
//!   the turn a Babylonian city came within ten tiles.
//! - civvis-t11-20261211T025803Z (Germany, Deity duel): the control. Brazil
//!   read at t30; no Brazilian city known until t33, and the alarm fired
//!   that very turn (Belém, 6 tiles).
//!
//! Off: nothing changes (with version 1 on, version 1 runs exactly). Grep
//! the journal for `outgrown-army-holds-the-claims-2:`.

use super::*;

impl AdvancedAi {}

#[cfg(test)]
mod tests;
