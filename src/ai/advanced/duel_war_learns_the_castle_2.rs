//! `duel-war-learns-the-castle-2`: in the live duel, the capital's next wall
//! tier is learned and built before the declaration. Once the rival fields at
//! least our power and its siege engine or a war party stands near our
//! original capital at peace, the stock duel wall goal
//! ([`AdvancedAi::native_duel_capital_wall_research`]) allows
//! [`DUEL_CASTLE_2_RESEARCH_TURNS`] of research and
//! [`DUEL_CASTLE_2_BUILD_TURNS`] of building for Castles or Siege Tactics,
//! and the capital's wall claim
//! ([`AdvancedAi::claim_native_duel_capital_wall`]) puts the walls in its
//! queue. At war it reads as version 1 does: the rival at least our power.
//!
//! **Why (live duels, 12-11..13).** Five duels on disk ended in the rival's
//! Conquest. Three original capitals fell behind Ancient Walls (100 wall
//! points) with Castles never learned:
//! - `civvis-t12-20261212T135429Z` (Emperor): fell t117.
//! - `civvis-t12-20261212T135913Z` (Immortal): fell t152.
//! - `civvis-t12-20261213T000445Z` (Immortal, Georgia): fell t144.
//!
//! In 000445Z research walked "toward advanced flight, which conquest needs"
//! from t85 to t140 and held 37 technologies with Flight and Radio, but no
//! Castles. From t107 Georgia's engines or a war party stood within eight
//! tiles of Canberra at peace on 35 turns, which `shooters-man-the-capital`
//! logged as "N engine(s) within 8 tiles and a party of N within 6, of
//! Georgia (at peace)". Georgia fielded 1.0-1.7 times our power through
//! t130-142.
//! - It declared at t142 and took the capital, and the game, at t144.
//! - Version 1 reads only a war, so it had two turns.
//! - `capital-walls-before-the-surprise` reads twice our power, so it never
//!   read.
//! - The stock goal reads at peace only for a truce frontier or Deity
//!   Pangaea armour.
//!
//! Version 1's evidence (9 of 14 traced Deity duel capitals behind Ancient
//! Walls, as late as t115-148) is in `advanced/duel_war_learns_the_castle.rs`.
//!
//! **The watch.** At peace with the rival, one of these, visible this turn:
//! - its siege engine (a siege unit, Battering Ram or Siege Tower) within
//!   [`DUEL_CASTLE_2_ENGINE_TILES`] of our original capital;
//! - [`DUEL_CASTLE_2_PARTY`] or more of its land soldiers within
//!   [`DUEL_CASTLE_2_PARTY_TILES`].
//!
//! Those radii are `shooters-man-the-capital`'s.
//!
//! **What it changes.** Only on the stock goal's own board: the live duel wall
//! profile, the capital's current tier standing, the next tier's technology
//! researchable and unknown. Every other check of the goal still holds: a
//! technology finishing this turn finishes first, a near Advanced Flight still
//! wins, and the game must have the turns left. The claim keeps an invested
//! unit or an item that finishes within a turn, and a wall already begun. Off,
//! nothing changes.

use super::AdvancedAi;
use crate::game::Game;
use crate::name::Name;

/// Most turns of research the watch allows the next wall tier: version 1's.
#[allow(non_snake_case)]
#[inline(always)]
pub(crate) fn DUEL_CASTLE_2_RESEARCH_TURNS() -> f64 { crate::ai::knobs::f(508, 8.0) }

/// Most turns the capital may need to build the walls: version 1's.
#[allow(non_snake_case)]
#[inline(always)]
pub(crate) fn DUEL_CASTLE_2_BUILD_TURNS() -> f64 { crate::ai::knobs::f(505, 8.0) }

/// The rival's observed power, as a share of ours, at which the watch reads.
/// Georgia stood at 1.0-1.7 in the twelve turns before it declared.
#[allow(non_snake_case)]
#[inline(always)]
pub(crate) fn DUEL_CASTLE_2_POWER_RATIO() -> f64 { crate::ai::knobs::f(507, 1.0) }

/// How near the capital a rival siege engine is read.
pub(crate) const DUEL_CASTLE_2_ENGINE_TILES: i32 = 8;

/// How near the capital a rival soldier counts toward a party.
pub(crate) const DUEL_CASTLE_2_PARTY_TILES: i32 = 6;

/// Rival soldiers that make a party.
#[allow(non_snake_case)]
#[inline(always)]
pub(crate) fn DUEL_CASTLE_2_PARTY() -> usize { crate::ai::knobs::z(506, 2) }

/// The duel's rival seat, as the stock duel goal reads it.
#[allow(non_snake_case)]
#[inline(always)]
fn DUEL_RIVAL() -> usize { crate::ai::knobs::z(520, 1) }

impl AdvancedAi {
    /// At peace, the rival's visible engines within
    /// [`DUEL_CASTLE_2_ENGINE_TILES`] and soldiers within
    /// [`DUEL_CASTLE_2_PARTY_TILES`] of the city `cid`, when either reads
    /// (an engine, or a party). `None` otherwise.
    pub(super) fn duel_castle_2_watch(g: &Game, pid: usize, cid: u32) -> Option<(usize, usize)> {
        let home = g.cities.get(&cid)?.pos;
        let visible = g.player_vision_frame(pid);
        let (mut engines, mut soldiers) = (0, 0);
        for unit in g.units.values() {
            if unit.owner != DUEL_RIVAL() || unit.hp <= 0 {
                continue;
            }
            let distance = g.wdist(unit.pos, home);
            if distance > DUEL_CASTLE_2_ENGINE_TILES {
                continue;
            }
            let spec = &g.rules.units[unit.kind];
            if matches!(spec.domain.as_deref(), Some("sea" | "air"))
                || !g.sees(&visible, unit.pos)
                || !g.unit_visible_to(unit.id, pid)
            {
                continue;
            }
            let engine = (spec.class == "military" && spec.siege)
                || matches!(unit.kind.as_str(), "battering_ram" | "siege_tower");
            if engine {
                engines += 1;
            } else if distance <= DUEL_CASTLE_2_PARTY_TILES
                && spec.class == "military"
                && spec.promotion_class != "recon"
                && (spec.is_melee_capable() || spec.has_ranged_attack())
                && !g.is_embarked(unit)
            {
                soldiers += 1;
            }
        }
        (engines > 0 || soldiers >= DUEL_CASTLE_2_PARTY()).then_some((engines, soldiers))
    }

    /// The research and build limits for the capital `cid`'s next wall
    /// technology `tech` while the gene calls for it: at war with a rival
    /// fielding at least our power, or at peace with that rival under the
    /// watch. `None` otherwise, always with the gene off, and on a truce
    /// frontier, which keeps its own limits.
    ///
    /// `duel-war-learns-the-castle-3` carries this version and reads at
    /// peace without the watch, Masonry included. See
    /// `advanced/duel_war_learns_the_castle_3.rs`.
    pub(super) fn duel_castle_2_limits(
        &self,
        g: &Game,
        pid: usize,
        cid: u32,
        tech: Name,
        truce_warning: bool,
    ) -> Option<(f64, f64)> {
        if !self.duel_war_learns_the_castle_3 || truce_warning || !self.duel_castle_tier_tech(tech)
        {
            return None;
        }
        let (Some(&ours), Some(&theirs)) = (
            g.observed_military_power.get(&pid),
            g.observed_military_power.get(&DUEL_RIVAL()),
        ) else {
            return None;
        };
        if !(ours.is_finite()
            && theirs.is_finite()
            && ours > 0.0
            && theirs >= DUEL_CASTLE_2_POWER_RATIO() * ours)
        {
            return None;
        }
        (g.is_at_war(pid, DUEL_RIVAL())
            || self.duel_war_learns_the_castle_3
            || Self::duel_castle_2_watch(g, pid, cid).is_some())
        .then_some((DUEL_CASTLE_2_RESEARCH_TURNS(), DUEL_CASTLE_2_BUILD_TURNS()))
    }

    /// The claim's journal reason while the gene calls for the walls. At
    /// peace with no watch only version 3 calls them.
    pub(super) fn duel_castle_2_warning(g: &Game, pid: usize, cid: u32) -> String {
        let power = |seat: usize| g.observed_military_power.get(&seat).copied().unwrap_or(0.0);
        let ratio = power(DUEL_RIVAL()) / power(pid).max(1.0);
        let at_war = g.is_at_war(pid, DUEL_RIVAL());
        match Self::duel_castle_2_watch(g, pid, cid) {
            Some((engines, soldiers)) if !at_war => format!(
                "duel-war-learns-the-castle-2: at peace the rival fields {ratio:.1}x our power \
                 with {engines} engine(s) within {DUEL_CASTLE_2_ENGINE_TILES} tiles and \
                 {soldiers} soldier(s) within {DUEL_CASTLE_2_PARTY_TILES}"
            ),
            None if !at_war => format!(
                "duel-war-learns-the-castle-3: at peace the rival fields {ratio:.1}x our power; \
                 the duel's capital is the game"
            ),
            _ => format!(
                "duel-war-learns-the-castle-2: at war the rival fields {ratio:.1}x our power"
            ),
        }
    }
}

#[cfg(test)]
mod tests;
