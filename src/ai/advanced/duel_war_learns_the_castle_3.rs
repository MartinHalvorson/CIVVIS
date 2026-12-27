//! `duel-war-learns-the-castle-3`: in the live duel, the capital climbs its
//! wall tiers at peace while the rival fields at least our power, with or
//! without version 2's watch, and an unwalled capital raises Ancient Walls
//! the same way.
//!
//! **Why (live duels, 12-13, version 2 armed on the Domination lane).**
//! Version 2 calls the next tier at peace only while a rival siege engine
//! stands within 8 tiles of the capital or two of its soldiers within 6. In
//! the duels that carried it, that watch never read before the declaration:
//! every one of its calls came at war.
//! - `civvis-t12-20261213T104831Z` (Immortal): Castles learned at t100, the
//!   capital behind Ancient Walls until the war at t141. Version 2 then
//!   raised Medieval Walls (4 turns) and Renaissance Walls (5 turns).
//! - `civvis-t12-20261213T125402Z` (Deity): Castles at t100, Ancient Walls
//!   until the war at t139, then both tiers in 3 and 4 turns.
//! - `civvis-t12-20261213T083022Z` (Immortal): 51 turns at peace from t113
//!   with the next tier's technology known, the rival at a median 4.6 times
//!   our power; the capital fell at t179 and the game with it.
//!
//! Across the 21 duels on disk that carried version 2, 11 held their
//! capital a tier below what our technologies allowed for 467 turns at peace
//! while the rival fielded at least our power (median 1.2 to 4.6 times by
//! game). In five duels the capital stood with no walls at all for 40 to 100
//! turns after Masonry (`civvis-t12-20261213T155633Z`: Masonry at t47, Ancient
//! Walls at t147; it fell at t167). In a duel the original capital is the
//! game: its fall is the rival's Conquest victory, whatever else we hold
//! (`civvis-t12-20261213T202114Z` lost it with 12 cities standing).
//!
//! **What it changes.** Only on the stock duel goal's own board (the live
//! duel wall profile: the mirrored seat, Online speed, Domination and Score
//! only, two majors). The seat's own target does not matter: a quiet duel
//! plays for Score from live turn 62 (`stalled-conquest-takes-science`), and
//! a seat dealt a victory the lobby lacks holds no target. While the profile
//! asked for Domination, 19 of the 31 duels whose capital fell since 12-20
//! had its Medieval Walls on offer for 10 or more turns: ten never built them
//! and nine built them late.
//! - At peace, a rival fielding at least our power calls the capital's next
//!   tier with version 2's limits (8 turns of research, 8 of building) and no
//!   watch. At war it reads as version 2 does.
//! - From [`DUEL_CASTLE_3_ANCIENT_FROM_STANDARD`] (live turn 30 at Online
//!   speed), the capital with no walls (the host reads no wall points and the
//!   City Center has no Walls) takes Ancient Walls, behind Masonry, as its
//!   next tier. The opening's Settlers keep the capital before then; the
//!   earliest live duel declaration on disk came at t42.
//!
//! Version 3 carries version 2. Everything else the goal and its claim check
//! still holds: a technology finishing this turn finishes first, a near
//! Advanced Flight still wins, the game must have the turns left, and the
//! claim keeps an invested unit or an item that finishes within a turn.
//! Grep the journal for `duel-war-learns-the-castle-3:`.

use super::AdvancedAi;
use crate::game::{Game, Item};
use crate::name::Name;

/// The standard turn from which an unwalled duel capital takes Ancient Walls:
/// live turn 30 at Online speed.
#[allow(non_snake_case)]
#[inline(always)]
pub(crate) fn DUEL_CASTLE_3_ANCIENT_FROM_STANDARD() -> u32 { crate::ai::knobs::u(509, 45) }

impl AdvancedAi {
    /// `duel-war-learns-the-castle-3`: the capital `cid`'s first wall tier,
    /// Ancient Walls behind Masonry, while it has none. `None` with the gene
    /// off, before [`DUEL_CASTLE_3_ANCIENT_FROM_STANDARD`], without a host
    /// wall reading, and for a walled or fallen capital.
    pub(super) fn duel_castle_3_ancient_wall(
        &self,
        g: &Game,
        cid: u32,
    ) -> Option<(u32, Item, Name)> {
        if !self.duel_war_learns_the_castle_3
            || g.turn < g.standard_duration(DUEL_CASTLE_3_ANCIENT_FROM_STANDARD())
        {
            return None;
        }
        let city = g.cities.get(&cid)?;
        let walls = crate::name!("walls");
        (g.observed_city_max_wall_hp.get(&cid).copied()? == 0
            && city.hp > 0
            && !city.buildings.contains(&walls))
        .then_some((
            cid,
            Item::Building { building: walls },
            crate::name!("masonry"),
        ))
    }

    /// Whether `tech` unlocks a capital wall tier the duel limits read:
    /// Castles and Siege Tactics, and Masonry with version 3 on.
    pub(super) fn duel_castle_tier_tech(&self, tech: Name) -> bool {
        tech == crate::name!("castles")
            || tech == crate::name!("siege_tactics")
            || (self.duel_war_learns_the_castle_3 && tech == crate::name!("masonry"))
    }
}

#[cfg(test)]
mod tests;
