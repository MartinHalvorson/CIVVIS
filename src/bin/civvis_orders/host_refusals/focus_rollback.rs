//! Voronezh tried a Production focus for its Spaceport three turns running.
//! Each time Food went from +5 to -5 and Production stayed at 71. Remember
//! that trial for one more turn only if the same city reports the original
//! work and yields again. A release without our own trial proves nothing.

use super::citizen_growth;
use civvis::mirror::{StateCity, StateSnapshot};
use std::collections::BTreeMap;

#[derive(Clone, Default)]
pub(super) struct Trials(BTreeMap<i64, Trial>);

#[derive(Clone)]
struct Trial {
    turn: u32,
    frame: u32,
    site: (i32, i32),
    population: i32,
    housing: f64,
    build: String,
    production: f64,
    surplus: f64,
    reversed: bool,
}

impl Trial {
    fn same_city(&self, city: &StateCity) -> bool {
        self.site == (city.x, city.y)
            && self.population == city.pop
            && Some(self.housing) == city.housing
            && Some(self.build.as_str()) == city.producing.as_deref()
    }
}

fn undamaged(state: &StateSnapshot, id: i64) -> Option<&StateCity> {
    state.cities.iter().find(|c| {
        c.id == id
            && c.damage == 0.0
            && c.wall_damage == 0.0
            && c.production.is_finite()
            && c.production > 0.0
            && c.food_surplus.is_finite()
            && c.food_favored == Some(false)
            && c.food_disfavored == Some(false)
            && c.food_focus_managed == Some(false)
            && c.production_disfavored == Some(false)
    })
}

impl Trials {
    pub(super) fn begin_turn(&mut self, turn: u32) {
        self.0
            .retain(|_, t| t.reversed && t.turn.checked_add(1) == Some(turn));
    }

    // Called only for a managed, favored city with a measured Food deficit
    // for which we are actually sending the release.
    pub(super) fn release(&mut self, state: &StateSnapshot, id: i64) {
        if let Some(t) = self.0.get_mut(&id) {
            t.reversed = t.turn == state.turn
                && t.frame < state.frame
                && undamaged(state, id)
                    .is_some_and(|c| t.same_city(c) && c.production <= t.production);
        }
    }

    pub(super) fn repeat(&mut self, state: &StateSnapshot, id: i64, verb: &str) -> bool {
        if verb == "FAVOR_PRODUCTION_CAPPED" {
            return false;
        }
        let Some(city) = undamaged(state, id) else {
            return false;
        };
        let (Some(build), Some(housing)) = (city.producing.as_deref(), city.housing) else {
            return false;
        };
        let eligible = match verb {
            "FAVOR_PRODUCTION" => citizen_growth::is_space_build(Some(build)),
            "FAVOR_PRODUCTION_WONDER" => citizen_growth::DIPLO_WONDERS.contains(&build),
            _ => false,
        };
        if !eligible
            || !housing.is_finite()
            || housing < 0.0
            || city.production_favored != Some(false)
            || city.production_focus_managed != Some(false)
        {
            return false;
        }
        if let Some(t) = self.0.get(&id) {
            if t.turn == state.turn {
                return false;
            }
            if t.reversed
                && t.same_city(city)
                && t.production == city.production
                && t.surplus == city.food_surplus
            {
                return true;
            }
        }
        self.0.insert(
            id,
            Trial {
                turn: state.turn,
                frame: state.frame,
                site: (city.x, city.y),
                population: city.pop,
                housing,
                build: build.to_owned(),
                production: city.production,
                surplus: city.food_surplus,
                reversed: false,
            },
        );
        false
    }
}
