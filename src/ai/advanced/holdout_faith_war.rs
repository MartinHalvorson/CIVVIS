//! `holdout-keeps-the-faith-war`: no peace with a faith's founder while we
//! are that faith's last holdout and it is already taking our cities.
//!
//! A Religious Victory needs every living major's majority. When the founder's
//! faith holds every other major and we are the one still out, the war on the
//! founder is the only thing slowing its spreaders: our units condemn the
//! Missionaries and Apostles that enter our borders, and the founder sends its
//! spreaders to the front instead of past it. Across the religious losses of
//! 2026-10-13/14 the racer's spreaders reached our cities at 0.26 a turn at
//! war against 1.47 at peace.
//!
//! - Live Emperor 110038Z: at war with the Khmer (Buddhism, already holding
//!   Mali and Nubia, and 3 of our 7 cities) for 33 turns; at turn 114 we
//!   offered "the last window was a rout: 274 power against their 390", the
//!   Khmer took it, and Buddhism won at 116.
//! - Live Immortal 193955Z: peace with Kongo at 110, the religious loss at 120.
//!
//! The gene withholds every peace offer to, and refuses every peace offer
//! from, such a founder, whatever the reason the shipped clauses give. The
//! exit a besieged empire still needs stays: once a city of ours is falling
//! (`our_cities_falling`), peace is allowed again. A founder whose faith holds
//! none of our cities is spared: four match-point peace offers of the same
//! fortnight that the holdout survived had no city of ours on the racer's
//! faith.
//!
//! "Taking our cities" is a city of ours whose majority follows the faith, or
//! one it is converting: the faith at [`CONVERTING_SHARE`] of the city's
//! strongest pressure, the same line `home_conversion_threat` reacts to (on a
//! mirrored board, the host's next faith within its conversion clock).
//!
//! - `holdout-keeps-the-faith-war-2`: version two also keeps the war at match
//!   point whatever our cities' current conversion: while we are the
//!   founder's last holdout and its race reads [`MATCH_POINT_RACE`] or more,
//!   no peace with it is offered or accepted. Live Emperor 034356Z: we
//!   founded Buddhism and held 6 of 6 cities on it from turn 70 to 130 while
//!   Sweden's Protestantism held Macedon and Norway ("religion race reads
//!   75%" at 101 and 126). We were at war with Sweden from 40, offered peace
//!   from 116 ("no siege feasible … urgent Defend row at Quito unserved"),
//!   and peace closed the war at 126. Version one let it through because no
//!   city of ours was converting. Sweden's Apostles then flipped Caracas at
//!   131, Cuenca and Guayaquil at 132 and Quito at 134, and Sweden won on
//!   Religion at 134: a founder's cities fall in three to five turns once its
//!   spreaders walk in at peace. The exits: a city of ours actually falling
//!   (hit within two turns, or under fire on the board, at half health or
//!   less) or our capital under siege (hit within two turns or under fire),
//!   the war that threatens elimination. Short of match point, version two
//!   is version one.
//!
//! Off: unchanged.

use super::*;

/// A faith at this share of a city's strongest pressure is converting it.
#[allow(non_snake_case)]
#[inline(always)]
fn CONVERTING_SHARE() -> f64 { crate::ai::knobs::f(355, 0.6) }

impl AdvancedAi {
    /// Our cities following `faith` or being converted to it.
    pub(super) fn our_cities_on_the_faith(g: &Game, pid: usize, faith: &str) -> usize {
        g.player_city_ids(pid)
            .iter()
            .filter_map(|cid| g.cities.get(cid))
            .filter(|city| {
                if g.city_religion(city) == Some(faith) {
                    return true;
                }
                let top = city.pressure.values().fold(0.0f64, |a, b| a.max(*b));
                top > 0.0
                    && city
                        .pressure
                        .get(faith)
                        .is_some_and(|pressure| *pressure + 1e-9 >= top * CONVERTING_SHARE())
            })
            .count()
    }
}

#[cfg(test)]
mod tests;
