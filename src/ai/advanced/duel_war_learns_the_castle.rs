//! `duel-war-learns-the-castle`: in a native duel at war with a rival who
//! fields at least our power, the capital's next wall tier asks for Castles
//! when it is up to [`DUEL_WAR_CASTLE_RESEARCH_TURNS`] of research away, with
//! no siege gun in sight.
//!
//! **Why (T11/T12 Deity duels, 2026-12-05..09).** The Lv 8 duel cell stands at
//! 4 wins and 132 losses, 81 of them to the rival's Conquest. Of the 14
//! Conquest losses still on disk, 9 original capitals fell behind Ancient
//! Walls (100 wall points), as late as turns 115-148. Castles needed no
//! missing prerequisite at the declaration in any of the four traced, at
//! 195 Science (390 at Online speed): 2 turns at 105 a turn, 3 at 66, 5 at 48,
//! 7 at 29. Research went elsewhere for the whole war:
//! - civvis-t11-20261208T151104Z: war t105, then Astronomy, Machinery,
//!   Scientific Theory, Flight, Astrology, Gunpowder, Metal Casting, Radio,
//!   Celestial Navigation, Ballistics, Economics, Sanitation; Castles t138,
//!   the capital fell t140.
//! - civvis-t11-20261208T132720Z: war t81, then Buttress, Cartography, Square
//!   Rigging, Banking, Mass Production, Industrialization; Castles t112, the
//!   capital fell t115.
//! - civvis-t11-20261208T052632Z: war t138, Castles never; fell t148.
//!
//! The armed `war-front-walls-climb-the-tiers` ordered Medieval Walls the
//! turn Castles landed in both games that learned it (014555Z t137, 151104Z
//! t138), so the missing piece is the research. The stock duel wall goal
//! ([`AdvancedAi::native_duel_capital_wall_research`]) takes Castles only
//! within 3 turns and only with a siege gun and escort or a stronger armoured
//! column in sight, which a Deity rival's army rarely shows before the siege.
//!
//! **What the gene does.** On that goal's own board (the native duel wall
//! profile, Ancient Walls standing, Castles researchable and unknown), at war
//! with the rival, and with the rival's observed military power at least
//! ours, the goal allows [`DUEL_WAR_CASTLE_RESEARCH_TURNS`] of research and
//! [`DUEL_WAR_CASTLE_BUILD_TURNS`] of building and skips the sighting. Every
//! other check of the stock goal still holds: a tech finishing this turn
//! finishes first, a near Advanced Flight still wins, and the game must have
//! the turns left. Off, nothing changes.

use super::AdvancedAi;
use crate::game::Game;
use crate::name::Name;

/// Most turns of research the war allows Castles. Covers the 5-7 turns of the
/// slower traced seats (48 and 29 Science a turn).
#[allow(non_snake_case)]
#[inline(always)]
fn DUEL_WAR_CASTLE_RESEARCH_TURNS() -> f64 { crate::ai::knobs::f(525, 8.0) }

/// Most turns the capital may need to build the Medieval Walls after; the cap
/// `war-front-walls-climb-the-tiers` builds under.
#[allow(non_snake_case)]
#[inline(always)]
fn DUEL_WAR_CASTLE_BUILD_TURNS() -> f64 { crate::ai::knobs::f(523, 8.0) }

/// The rival's observed power, as a share of ours, at which the war calls for
/// the tier. Every traced Deity war stood at 4.2-8.1.
#[allow(non_snake_case)]
#[inline(always)]
fn DUEL_WAR_CASTLE_POWER_RATIO() -> f64 { crate::ai::knobs::f(524, 1.0) }

impl AdvancedAi {
    /// The research and build limits for Castles while the war calls for it,
    /// or `None` (always with the gene off). See the module.
    pub(super) fn duel_war_castle_limits(
        &self,
        g: &Game,
        pid: usize,
        tech: Name,
        truce_warning: bool,
    ) -> Option<(f64, f64)> {
        if !self.duel_war_learns_the_castle
            || truce_warning
            || tech != crate::name!("castles")
            || !g.is_at_war(pid, 1)
        {
            return None;
        }
        let (Some(&ours), Some(&theirs)) = (
            g.observed_military_power.get(&pid),
            g.observed_military_power.get(&1),
        ) else {
            return None;
        };
        (ours.is_finite()
            && theirs.is_finite()
            && ours > 0.0
            && theirs >= DUEL_WAR_CASTLE_POWER_RATIO() * ours)
            .then_some((DUEL_WAR_CASTLE_RESEARCH_TURNS(), DUEL_WAR_CASTLE_BUILD_TURNS()))
    }
}

#[cfg(test)]
mod tests;
