//! Opt-in gene `spreaders-share-out-the-targets`: a spreader leaves a city
//! that the charges already walking to it will convert.
//!
//! **Why (12-22).** Every spreader scores the open cities by itself, and a
//! cheap city is the best one for all of them. Eight recorded Religion games
//! against RHAI v5 (12-14 to 12-22), read turn by turn: on a turn with two or
//! more spreaders on the march, 5.6 of them walked to 2.0 cities while 9.7
//! were open. Five units or more to one city brought 25.3 charges to a need
//! of 2.7. Over all marches, 72% of the charges walking to a city were more
//! than it needed. The city converts, and the rest of the group turns round.
//! `planned_conversions` sees only the spreads already ordered this turn, so
//! it frees the others on the turn the city falls and not before.
//!
//! **What it does.** An offensive spreader drops a foreign city from its
//! targets when the other spreaders walking to it, all of them nearer than
//! this one, convert it with [`SPARE_CHARGES`] to spare. The nearest units
//! keep the city and the later ones go elsewhere. When every target is
//! covered the list stays as it was. Off, nothing changes.

use super::religion_seat_counts_the_pressure::FlipRows;
use super::*;

/// Charges beyond the need a city keeps before it counts as covered: some
/// units die on the way, and rival pressure grows.
pub(crate) const SPARE_CHARGES: usize = 2;

/// Turns after its last step that a unit still counts as walking.
const WALKING_TURNS: u32 = 2;

impl AdvancedAi {
    /// The foreign cities of `targets` that nearer spreaders of `religion`
    /// already cover. Empty when that would leave `uid` without a target.
    pub(super) fn cities_nearer_spreaders_cover(
        &self,
        g: &Game,
        pid: usize,
        uid: u32,
        religion: &str,
        targets: impl Iterator<Item = u32>,
    ) -> BTreeSet<u32> {
        let mut covered = BTreeSet::new();
        if !self.spreaders_share_out_the_targets {
            return covered;
        }
        let Some(from) = g.units.get(&uid).map(|unit| unit.pos) else {
            return covered;
        };
        let walking = self.spreader_targets.borrow();
        let mut open = 0;
        for cid in targets {
            open += 1;
            let Some(city) = g.cities.get(&cid).filter(|city| city.owner != pid) else {
                continue;
            };
            let mine = (g.wdist(from, city.pos), uid);
            let mut nearer: Vec<(i32, u32)> = walking
                .iter()
                .filter(|(other, kept)| {
                    **other != uid && kept.city == city.pos && g.turn <= kept.walked + WALKING_TURNS
                })
                .filter_map(|(other, _)| {
                    let unit = g.units.get(other)?;
                    (unit.owner == pid
                        && unit.charges > 0
                        && unit.religion.as_deref() == Some(religion))
                    .then(|| (g.wdist(unit.pos, city.pos), *other))
                })
                .filter(|other| *other < mine)
                .collect();
            nearer.sort_unstable();
            let charges: Vec<(f64, f64)> = nearer
                .iter()
                .flat_map(|(_, other)| {
                    let strength = Self::spreader_strength(g, *other);
                    std::iter::repeat_n(strength, g.units[other].charges as usize)
                })
                .collect();
            let Some(sure) = charges.len().checked_sub(SPARE_CHARGES) else {
                continue;
            };
            // A live city without rows is unknown: leave it on the list.
            let Some(mut rows) = FlipRows::read(g, city, religion) else {
                continue;
            };
            for strength in &charges[..sure] {
                rows.add_spread(*strength);
            }
            if sure > 0 && rows.holds() {
                covered.insert(cid);
            }
        }
        if covered.len() == open {
            covered.clear();
        }
        covered
    }
}

#[cfg(test)]
mod tests;
