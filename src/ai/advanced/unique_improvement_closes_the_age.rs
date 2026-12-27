//! `unique-improvement-closes-the-dark-age`: a seat one to four Era Score
//! short of a Normal Age near the era's close sends a Builder to place its
//! first unique improvement, a Historic Moment
//! (`MOMENT_IMPROVEMENT_CONSTRUCTED_FIRST_UNIQUE`, 4) that costs one charge.
//!
//! ## What the live games say
//!
//! Emperor to Deity live games of 2026-12-11..13 (62 games): 116 Dark Age
//! entries, short of the Normal threshold by a median of 5 Era Score; 46 were
//! three or less short and 80 six or less. The Dark Age is where our own
//! cities flip: 25 of the 29 own-founded cities lost to Loyalty in those days
//! went in our Dark Age, mostly towns of one to eight citizens at peace.
//!
//! The first unique improvement is +4 and one Builder charge, yet it stood
//! unlocked and unbuilt at several of those near misses:
//! - Persia `civvis-t1*-20261212T021336Z`: Dark at t90, 1 short; the
//!   Pairidaeza unlocks with Early Empire; the first came at t120;
//! - Cree `20261213T035308Z`: Dark at t51, 1 short; the Mekewap unlocks with
//!   Pottery; the first came at t66;
//! - Nubia `20261213T020104Z`: Dark at t51, 1 short; the Nubian Pyramid
//!   unlocks with Masonry; the first came at t83;
//! - Gran Colombia `20261213T014107Z`: Dark at t113, 3 short; the first
//!   Hacienda came at t120.
//!
//! The existing closers cover the first ship, the first unique unit, the
//! first strategic unit and barbarian camps; none uses the improvement.
//!
//! ## What the gene does
//!
//! While the seat is 1 to 4 Era Score short of its Normal threshold, has never
//! earned the Moment, and the era closes within
//! [`UNIQUE_IMPROVEMENT_WINDOW_STANDARD`] standard turns (the host's countdown,
//! or the speed's era schedule before it starts), every legal tile for one of
//! the seat's own unique improvements is priced
//! [`UNIQUE_IMPROVEMENT_AGE_PREMIUM`] above its yields in the Builder's
//! ranking, so the nearest Builder with a charge walks to one and places it.
//! Like the unique-unit closer it never pulls the +4 forward when it would not
//! turn this era's Dark Age Normal. Off, every price is unchanged.

use super::*;

/// The Moment the first unique improvement scores.
const UNIQUE_IMPROVEMENT_MOMENT: &str = "MOMENT_IMPROVEMENT_CONSTRUCTED_FIRST_UNIQUE";

/// Standard turns before the era closes inside which the premium applies
/// (eight on Online). A Builder walks two tiles a turn and places the
/// improvement the turn it arrives.
#[allow(non_snake_case)]
#[inline(always)]
pub(super) fn UNIQUE_IMPROVEMENT_WINDOW_STANDARD() -> u32 { crate::ai::knobs::u(1781, 10) }

/// What the closing improvement adds to its tile's price in the Builder's
/// ranking. Live Builder jobs of 12-13 were worth a median 10.9, 39.9 at the
/// 90th percentile and 127.7 at the 99th, so this outranks nearly every
/// ordinary job without making a far tile beat a near one by travel alone.
#[allow(non_snake_case)]
#[inline(always)]
pub(super) fn UNIQUE_IMPROVEMENT_AGE_PREMIUM() -> f64 { crate::ai::knobs::f(1780, 120.0) }

impl AdvancedAi {
    /// `unique-improvement-closes-the-dark-age`: Era Score short and turns
    /// left, when the first unique improvement would turn this era's Dark Age
    /// Normal and the era closes inside the window. `None` with the gene off.
    pub(super) fn unique_improvement_age_short(&self, g: &Game, pid: usize) -> Option<(i64, u32)> {
        if !self.unique_improvement_closes_the_dark_age {
            return None;
        }
        let player = g.players.get(pid)?;
        if !player.is_major() {
            return None;
        }
        let moment = g.rules.historic_moments.get(UNIQUE_IMPROVEMENT_MOMENT)?;
        let short = player.normal_age_threshold - player.era_score;
        if !(1..=moment.era_score).contains(&short) {
            return None;
        }
        let awarded = player
            .counters
            .get(&format!(
                "historic_moment_awards:{UNIQUE_IMPROVEMENT_MOMENT}"
            ))
            .copied()
            .unwrap_or(0)
            > 0;
        if awarded {
            return None;
        }
        let left = Self::unique_unit_era_end(g).checked_sub(g.turn)?;
        (left > 0 && left <= g.standard_duration(UNIQUE_IMPROVEMENT_WINDOW_STANDARD()))
            .then_some((short, left))
    }

    /// `unique-improvement-closes-the-dark-age`: the premium `improvement`
    /// earns at a tile of `pid`'s while it would close the age. Zero for any
    /// improvement that is not the seat's own unique one, and zero with the
    /// gene off, so every price is unchanged until it fires.
    pub(super) fn unique_improvement_age_premium(
        &self,
        g: &Game,
        pid: usize,
        improvement: &str,
    ) -> f64 {
        if !self.unique_improvement_closes_the_dark_age {
            return 0.0;
        }
        let ours = g
            .rules
            .improvements
            .get(improvement)
            .and_then(|spec| spec.unique_to.as_deref())
            .is_some_and(|civilization| g.owns_civ_unique(pid, civilization));
        if !ours
            || g.players[pid]
                .counters
                .contains_key(&format!("historic_moment:unique_improvement:{improvement}"))
        {
            return 0.0;
        }
        if self.unique_improvement_age_short(g, pid).is_none() {
            return 0.0;
        }
        UNIQUE_IMPROVEMENT_AGE_PREMIUM()
    }

    /// Journal an improvement the premium decided, after the engine accepted
    /// it. `closing` is what [`Self::unique_improvement_age_short`] said
    /// before the order, since the order itself books the Moment.
    pub(super) fn note_unique_improvement_closes_the_age(
        &self,
        g: &Game,
        pos: Pos,
        improvement: &str,
        closing: Option<(i64, u32)>,
    ) {
        let Some((short, left)) = closing else {
            return;
        };
        let place = g.map.tiles[&pos]
            .owner_city
            .and_then(|city| g.cities.get(&city))
            .map_or_else(|| format!("{pos:?}"), |city| city.name.to_string());
        think!(self.journal(), Expansion, Decision,
            "{place} places the first {} to close the Age", crate::reasoning::plain(improvement);
            "unique-improvement-closes-the-dark-age: {short} Era Score short of a Normal Age, \
             the first unique improvement is worth 4; {left} turns left in the era"; pos);
    }
}

#[cfg(test)]
mod tests;
