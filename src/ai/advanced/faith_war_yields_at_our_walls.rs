//! `faith-war-yields-at-our-walls`: a faith war stops vetoing peace once the
//! rival's army has reached our cities.
//!
//! **Why (live Deity, 6-player Continents, Diplomatic victory on,
//! `civvis-t11-20261211T060828Z`, Egypt).** At t92
//! `faith-strike-wipes-the-spreaders` declared on Sweden to condemn its
//! Missionaries (435 power against their steady 370). From t94
//! `own-flip-faith-war-asks-no-power` kept that war on every turn to t151,
//! because four of our six cities followed Sweden's faith ("a peace now lets
//! its spreaders back in"). Sweden's power ran 363 → 492 → 593 → 1151 against
//! our 262 → 293 → 190 → 435. Its army reached Aleppo at t108, Medina at
//! t111 (47 of 100 walls, "losing 62 a turn"), and took Medina at t116,
//! Jeddah at 135, Cairo (the capital) at 140 and Damietta at 145; Homs
//! flipped on loyalty at 147. One peace request went out in those 57 turns
//! (t113, while Medina read as falling; refused). The keep's only exits are a
//! city of ours "falling" (hit within two turns and at or under 100 health)
//! and the one-war rule's rout, and a walled city reads 191 of 200 health
//! until the turn or two before it falls, so the keep was back the turn after
//! each loss. Sweden signed the first peace asked after the keep lapsed (t152).
//! The seat ended at 18 of 20 Diplomatic points with one city when Inca won
//! on Science at t193.
//!
//! `own-flip-faith-war-asks-no-power` was built on 4-player Tiny Pangaea
//! games where a founder's faith war cost 0.22 cities in 30 turns: there the
//! founder fought with Missionaries, not an army. This gene keeps that war,
//! and every other reason the family keeps a faith war, until the army comes.
//!
//! **What the gene does.** [`AdvancedAi::faith_war_at_our_walls`] reads a
//! city that `rival` holds and we founded, or a city of ours hit within
//! [`WALLS_HIT_TURNS`] turns with a land soldier of `rival` within
//! [`WALLS_REACH`] tiles. While it holds, `faith_war_keeps_the_war` no longer
//! keeps the war on a converting city, the small-world reading or the
//! own-flip reading; the peace desk decides as it does without a faith war,
//! and the rival is free to refuse. `faith-war-at-match-point`'s keep (the
//! founder one step from a Religious Victory) is untouched. The release is
//! journalled once a turn under the gene's tag. Off: unchanged.

use super::*;

/// Turns since a city of ours was hit that still count as an assault.
pub(crate) const WALLS_HIT_TURNS: u32 = 2;

/// Tiles from a city of ours within which the rival's land soldier counts as
/// the assault on it.
pub(crate) const WALLS_REACH: i32 = 2;

impl AdvancedAi {}
