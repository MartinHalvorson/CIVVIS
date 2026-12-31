//! What a Rock Band brings to every stage, read once for all of them.
//!
//! A band looks at each farm, mine and district abroad, some seven hundred plots for one
//! tour. What its promotions add on a kind of place is the same at each of them, and so are
//! the rest of its career and what a visitor taken from one host is worth.

use super::*;
use crate::rules::{
    ROCK_BAND_LEVEL_DISTRICT_PREFIX, ROCK_BAND_LEVEL_IMPROVEMENT_PREFIX,
    TOURISM_BOMB_DISTRICT_PREFIX, TOURISM_BOMB_IMPROVEMENT_PREFIX,
};
use std::cell::{OnceCell, RefCell};

/// What promotions add, by the place they name.
type OnPlaces<'a> = Vec<(&'a str, f64)>;

/// What a band's promotions add at `place`.
pub(super) fn paid_at(places: &[(&str, f64)], place: &str) -> f64 {
    let here = places.iter().filter(|(named, _)| *named == place);
    here.map(|&(_, amount)| amount).sum()
}

/// A band as every stage finds it. The board does not change while it lives.
pub(crate) struct BandShow<'a> {
    pub(super) band: &'a Unit,
    /// The stages the host lights up for it, where the host says.
    pub(super) native_plots: Option<&'a BTreeSet<Pos>>,
    pub(super) improvement_tourism: OnPlaces<'a>,
    pub(super) improvement_levels: OnPlaces<'a>,
    /// A wonder counts as a district here.
    pub(super) district_tourism: OnPlaces<'a>,
    pub(super) district_levels: OnPlaces<'a>,
    pub(super) plays_in_nature: bool,
    pub(super) nature_levels: f64,
    /// What Goes to 11 adds for each civilization in earshot, in percent.
    pub(super) nearby_pct: f64,
    /// `false` only where it is known that the band has not played anywhere yet.
    pub(super) may_have_played: bool,
    career: OnceCell<f64>,
    /// What a visitor from each host is worth, by one weighing or the other.
    race: RefCell<Vec<(usize, f64)>>,
    bar: RefCell<Vec<(usize, f64)>>,
}

impl<'a> BandShow<'a> {
    /// For a look at one stage or two.
    pub(super) fn at_a_glance(g: &'a Game, band: &'a Unit) -> Self {
        let effects = || {
            (band.promotions.iter())
                .filter_map(|&held| g.rules.promotions.get_interned(held))
                .flat_map(|spec| spec.effects.iter())
        };
        let on_places = |prefix: &str| -> OnPlaces<'a> {
            effects()
                .filter_map(|(key, &amount)| Some((key.strip_prefix(prefix)?, amount)))
                .collect()
        };
        let facts = g.host_unit_facts.get(&band.id);
        Self {
            band,
            native_plots: facts.and_then(|facts| facts.concert_plots.as_ref()),
            improvement_tourism: on_places(TOURISM_BOMB_IMPROVEMENT_PREFIX),
            improvement_levels: on_places(ROCK_BAND_LEVEL_IMPROVEMENT_PREFIX),
            district_tourism: on_places(TOURISM_BOMB_DISTRICT_PREFIX),
            district_levels: on_places(ROCK_BAND_LEVEL_DISTRICT_PREFIX),
            plays_in_nature: g.promotion_effect(band, crate::name!("rock_nature_venue")) > 0.0,
            nature_levels: g.promotion_effect(band, crate::name!("rock_nature_levels")),
            nearby_pct: g.promotion_effect(band, crate::name!("rock_nearby_tourism_pct")),
            may_have_played: true,
            career: OnceCell::new(),
            race: RefCell::default(),
            bar: RefCell::default(),
        }
    }

    /// For a whole tour: whether the band has played at all is asked now, and each stage
    /// spared the question if it has not.
    fn on_tour(g: &'a Game, pid: usize, band: &'a Unit) -> Self {
        let concerts = format!("rock_concert:{}:", band.id);
        let mut counted = g.players[pid].counters.iter();
        Self {
            may_have_played: counted.any(|(key, _)| key.starts_with(&concerts)),
            ..Self::at_a_glance(g, band)
        }
    }

    /// The Tourism the band can still earn after this stage.
    pub(super) fn career(&self, g: &Game) -> f64 {
        *(self.career).get_or_init(|| g.rock_band_stage_future(self.band))
    }

    /// `Game::rock_concert_race_factor`, kept by host.
    pub(super) fn race_factor(&self, g: &Game, pid: usize, host: usize) -> f64 {
        kept(&self.race, host, || g.rock_concert_race_factor(pid, host))
    }

    /// `Game::rock_concert_bar_factor`, kept by host.
    pub(super) fn bar_factor(&self, g: &Game, pid: usize, host: usize) -> f64 {
        kept(&self.bar, host, || g.rock_concert_bar_factor(pid, host))
    }
}

fn kept(hosts: &RefCell<Vec<(usize, f64)>>, host: usize, ask: impl FnOnce() -> f64) -> f64 {
    let known = hosts.borrow().iter().find(|(of, _)| *of == host).copied();
    if let Some((_, factor)) = known {
        return factor;
    }
    let factor = ask();
    hosts.borrow_mut().push((host, factor));
    factor
}

impl Game {
    /// The show of `pid`'s band `uid` for a whole tour, or `None` where it cannot play.
    pub(crate) fn band_on_tour(&self, pid: usize, uid: u32) -> Option<BandShow<'_>> {
        let band = self.band_with_a_show(pid, uid)?;
        Some(BandShow::on_tour(self, pid, band))
    }

    fn band_with_a_show(&self, pid: usize, uid: u32) -> Option<&Unit> {
        (self.units.get(&uid)).filter(|unit| {
            unit.owner == pid && unit.kind == "rock_band" && !unit.promotions.is_empty()
        })
    }

    /// [`Self::tour_ai_value`] of one stage.
    #[cfg(test)]
    pub(crate) fn rock_concert_ai_value(&self, pid: usize, uid: u32, position: Pos) -> Option<f64> {
        self.tour_ai_value(&self.band_on_tour(pid, uid)?, pid, position)
    }

    /// [`Self::tour_stage_value`] of one stage.
    #[cfg(test)]
    pub(crate) fn rock_concert_stage_value(
        &self,
        pid: usize,
        uid: u32,
        position: Pos,
    ) -> Option<f64> {
        self.tour_stage_value(&self.band_on_tour(pid, uid)?, pid, position)
    }

    /// [`Self::tour_bar_value`] of one stage.
    #[cfg(test)]
    pub(crate) fn rock_concert_bar_value(
        &self,
        pid: usize,
        uid: u32,
        position: Pos,
    ) -> Option<f64> {
        self.tour_bar_value(&self.band_on_tour(pid, uid)?, pid, position)
    }
}
