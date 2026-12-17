//! `city-rings-hold-the-one-blow`: at war with a major, the heal rotation
//! leaves a healthy land soldier within two tiles of any city of ours on its
//! post, even where the danger field reads one blow there as removing it.
//!
//! The battle planner's rotation (`rotate_wounded`) walks a unit out "to
//! heal" when it is wounded (under `ROTATE_HP`) or exposed: the danger field
//! at its stand meets its health. The field charges every enemy blow that can
//! reach a tile to every unit at once, so against a Deity army every tile
//! around a city on the front reads lethal. A soldier walked out joins a
//! recovery formation, so the city's defence task force loses it too.
//! `defenders-hold-the-walls` keeps a healthy defender only once an enemy
//! soldier stands within two of the city, and `walls-release-the-one-blow`
//! hands a one-blow-lethal defender back to the rotation even then.
//! `duel-capital-ring-holds-the-one-blow` holds the ring, but only at our
//! original capital and only in a duel.
//!
//! **Why (Deity proxy, 2026-12-12).** `gene_screen` with five Deity chairs
//! declaring at the live odds (`--rival-war-pace 100`, Diplomatic and
//! Religious Victory off), 400 games: cities lost read at r -0.77 against the
//! seat's score share, and the games that lost three or more cities lost
//! 28.4 units to majors against 4.5, from the same walls, production, cities
//! and military at t50 and t100. Journals of seven Deity-proxy games: 232 of
//! 383 heal rotations walked out a unit at 50 hp or more, 58 of 77 in the
//! warriest game. In seed 2026121290262 (Mali) Maya declared at t110 with 1.4
//! times our power. That turn six full-health soldiers "rotate out to heal |
//! 100 hp, danger 100 where it stood" (88 hp for one swordsman). The Defend
//! Walata force of seven placed one unit, and the Anvil left "1 on the ring,
//! crossbowman in the city". Walata fell by t111.
//!
//! **What the gene does.** At war with a major, the rotation does not walk
//! out a land soldier of ours that is exposed but not wounded (at or over
//! `ROTATE_HP`) and stands within `WALL_DEFENDER_REACH` of a city of ours. It
//! is left to the steps after the rotation (the Anvil's posts, the ladder), as
//! the duel gene leaves its capital's ring. The wounded still rotate, and
//! nothing else changes. Off, nothing changes. Grep the journal for
//! `city-rings-hold-the-one-blow:`.

use super::*;

impl AdvancedAi {}
