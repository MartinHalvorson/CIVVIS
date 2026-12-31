//! What a rival makes a turn, as the host tells it.
//!
//! On a live board a rival's top bar is known, while its cities are drawn from what the
//! seat has seen of them. Each new board worked all of those cities out only to keep what
//! their sum lacks of the figure ([`HostMirror::observed_yield_adjustments`]), and a rule
//! that wanted the figure worked them out again to add the two. In recorded games of nine
//! civilizations that was 4.8% of everything the planner of the mod works out (30 positions,
//! 2026-12-30). So the board keeps the figure, and works the correction out for whoever
//! still asks for it.
use super::*;
use crate::fast_map::FastMap;
use std::sync::OnceLock;

#[cfg(test)]
mod tests;

/// Inputs measured on one board while calibrating the host's own cities.
/// Only the uncorrected plots, local supply and luxury split carry over.
/// A city's totals must wait for all three host corrections.
#[derive(Default)]
pub(crate) struct MeasuredCityInputs {
    plots: FastMap<Pos, Yields>,
    local: FastMap<u32, i64>,
    split: FastMap<usize, BTreeMap<u32, i64>>,
}

impl Game {
    /// Tile corrections, weariness, debt, available luxuries and city readings
    /// do not enter the raw yield of a tile. Apply the correction to that
    /// yield in the usual order when the city actually works it.
    pub(crate) fn take_measured_plots(&self) -> MeasuredCityInputs {
        let mut inputs = MeasuredCityInputs::default();
        if let Some(mut plots) = self.memo.tile_yields.entries() {
            inputs.plots = std::mem::take(&mut *plots);
        }
        inputs
    }
}

impl MeasuredCityInputs {
    /// After weariness and luxury counts are known. Neither the city's
    /// amenity adjustment (added after the split) nor housing changes these.
    pub(crate) fn take_amenities(&mut self, game: &Game) {
        if let Some(mut local) = game.memo.amenities.entries() {
            self.local = std::mem::take(&mut *local);
        }
        if let Some(mut split) = game.memo.lux_alloc.entries() {
            self.split = std::mem::take(&mut *split);
        }
    }

    /// Spend the readings in just the final pass of this calibration.
    pub(crate) fn for_city_totals(self, game: &Game) -> QueryMemo<'_> {
        if city::audits_every_game() {
            let _audit = game.query_memo();
            for (&pos, &raw) in &self.plots {
                assert_eq!(raw, game.modeled_tile_yields(pos), "plot {pos:?}");
            }
            for (&cid, &supply) in &self.local {
                assert_eq!(
                    supply,
                    game.city_local_amenities(&game.cities[&cid]),
                    "city {cid}"
                );
            }
            for (&pid, split) in &self.split {
                assert_eq!(
                    *split,
                    game.luxury_amenity_allocations_uncached(pid),
                    "player {pid}"
                );
            }
        }
        let memo = game.query_memo();
        if memo.is_outermost() {
            let tables = &game.memo;
            *tables.tile_yields.entries().unwrap() = self.plots;
            *tables.amenities.entries().unwrap() = self.local;
            *tables.lux_alloc.entries().unwrap() = self.split;
        }
        memo
    }
}

/// The figures of a seat's top bar that the host told, with everything the seat collects.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct ToldYields {
    pub(crate) food: Option<f64>,
    pub(crate) production: Option<f64>,
    pub(crate) science: Option<f64>,
    pub(crate) culture: Option<f64>,
    pub(crate) faith: Option<f64>,
}

impl ToldYields {
    /// What `modeled` lacks of each figure. Nothing where none was told.
    fn beyond(&self, modeled: &Yields) -> Yields {
        let lacks = |told: Option<f64>, modeled: f64| told.map_or(0.0, |told| told - modeled);
        Yields {
            food: lacks(self.food, modeled.food),
            production: lacks(self.production, modeled.production),
            science: lacks(self.science, modeled.science),
            culture: lacks(self.culture, modeled.culture),
            faith: lacks(self.faith, modeled.faith),
            ..Yields::default()
        }
    }
}

/// A rival's figures on this board, which stand while its cities are the ones they were
/// told with.
#[derive(Clone, Debug, Default)]
pub struct RivalYields {
    told: ToldYields,
    /// Worked out for the first who asks.
    correction: OnceLock<Yields>,
}

impl Game {
    /// Take `seat`'s figures from the host, in place of those it told before.
    pub(crate) fn tell_yields_of(&mut self, seat: usize, told: ToldYields) {
        let host = Arc::make_mut(&mut self.host);
        Arc::make_mut(&mut host.observed_yield_adjustments).remove(&seat);
        let rivals = Arc::make_mut(&mut host.observed_rival_yields);
        if told == ToldYields::default() {
            rivals.remove(&seat);
        } else {
            let correction = OnceLock::new();
            rivals.insert(seat, RivalYields { told, correction });
        }
    }

    /// The figures the host told of a rival, `None` for every other seat. A rule that wants
    /// what the rival makes reads them here, and asks its cities only for what was not told.
    pub(crate) fn told_yields(&self, seat: usize) -> Option<&ToldYields> {
        self.observed_rival_yields.get(&seat).map(|it| &it.told)
    }

    /// What `seat` makes beyond its cities and its own income
    /// ([`Game::player_yield_extras`]), as the host told it. `None` where it told nothing.
    pub fn yield_correction(&self, seat: usize) -> Option<Yields> {
        if let Some(rival) = self.observed_rival_yields.get(&seat) {
            let work_out = || rival.told.beyond(&self.modeled_yields(seat));
            return Some(*rival.correction.get_or_init(work_out));
        }
        self.observed_yield_adjustments.get(&seat).copied()
    }

    /// Whether [`Game::yield_correction`] has an answer.
    pub(crate) fn has_yield_correction(&self, seat: usize) -> bool {
        self.observed_rival_yields.contains_key(&seat)
            || self.observed_yield_adjustments.contains_key(&seat)
    }

    /// Put `seat`'s correction in place of its figures, before its cities become others:
    /// what a lost city made then leaves the sum with it.
    pub(super) fn settle_yields_of(&mut self, seat: usize) {
        if !self.observed_rival_yields.contains_key(&seat) {
            return;
        }
        let correction = self.yield_correction(seat);
        let host = Arc::make_mut(&mut self.host);
        Arc::make_mut(&mut host.observed_rival_yields).remove(&seat);
        if let Some(correction) = correction {
            Arc::make_mut(&mut host.observed_yield_adjustments).insert(seat, correction);
        }
    }

    /// Put every rival's correction in place of its figures.
    pub(super) fn settle_told_yields(&mut self) {
        let rivals: Vec<usize> = self.observed_rival_yields.keys().copied().collect();
        for seat in rivals {
            self.settle_yields_of(seat);
        }
    }

    /// What this board makes of `seat`'s cities and its own income.
    fn modeled_yields(&self, seat: usize) -> Yields {
        // Every city reads the same distribution of the seat's Luxuries.
        let cities = self.player_city_ids(seat);
        let _memo = (cities.len() > 1).then(|| self.city_yields_query_memo());
        let mut modeled = Yields::default();
        for cid in cities {
            modeled.add(self.city_yields(cid));
        }
        modeled.add(self.player_yield_extras(seat));
        modeled.add(self.arena_side_yields(seat));
        modeled
    }
}
