//! `war-upgrade-outranks-the-far-rocket`: while a major war reaches our
//! cities, a Science seat whose Rocketry beeline is still far takes the army
//! upgrade a few turns of research away before it walks on toward Rocketry.
//!
//! **Why (T11/T12 Deity, 2026-12-06/07).** `rival-launch-outranks-the-army-upgrade`
//! and `rocketry-before-the-landing` were written for a seat a few
//! technologies short of Rocketry (their games ran Radio to Rocketry). Live,
//! they open in the Medieval era: across 90 Deity games they chose 348
//! research steps in 35 games, and 326 of those came while the seat knew fewer
//! than 40 technologies (median about 30), with Rocketry dozens of
//! technologies away. Some of them came at war, with our cities falling:
//! - civvis-t12-20261207T124703Z (Korea, 26 techs, Greece 40, Cree 53 and
//!   landing): Greece declared at t99 and brought Bombards to Seoul. The seat
//!   researched Mass Production (t99), Industrialization (t101) and Steam
//!   Power (t110) "toward rocketry" while its army was ten Archers, three
//!   Warriors and three Pikemen. Iron Working (48 Science left) and Machinery
//!   (49 left, the Crossbowman) were under two turns of its 57 Science a turn.
//!   Seoul fell at t105 and five more cities by t115.
//! - civvis-t11-20261206T131353Z: thirteen Rocketry steps at war, t96-t150,
//!   from 24 to 39 techs, rivals 35-65.
//!
//! **What it does.** Off, it answers `None` and changes nothing. On, the
//! wartime modernization goal (the one-generation upgrade at least two of our
//! land soldiers wait on, already researched only while a major war is on)
//! takes the slot of the open Rocketry goal when all of these hold:
//! - the war has reached a city of ours: the plan names it threatened, it was
//!   attacked within [`FAR_ROCKET_ATTACK_MEMORY`] turns, or it stands damaged
//!   (a one-shot replay of a single board has no frame-to-frame attack
//!   reading, so the board's own two signals count too);
//! - the upgrade and its unknown prerequisites cost at most
//!   [`FAR_ROCKET_UPGRADE_TURNS`] turns of our Science;
//! - Rocketry and its unknown prerequisites still cost at least
//!   [`FAR_ROCKET_MIN_TURNS`] turns of it.
//!
//! It walks one generation at a time (the modernization reads the next
//! successor once the upgrade is known) and hands the slot back the turn any
//! condition fails. Every arm above the Rocketry goal keeps its place.

use super::*;

impl AdvancedAi {}
