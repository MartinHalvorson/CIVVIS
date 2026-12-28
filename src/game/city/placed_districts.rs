//! The districts of one city, looked up once for all the buildings in them.

use super::*;
use crate::rules::{BuildingSpec, Rules};
use crate::small_list::SmallList;

/// Where a building stands, which decides whether it works.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::game) enum Seat {
    CityCenter,
    /// The kind of district it asks for.
    District(Name),
}

impl Seat {
    pub(in crate::game) fn of(rules: &Rules, spec: &BuildingSpec) -> Self {
        match (spec.district).map(|district| rules.district_family_of(district)) {
            Some(family) if family != crate::name!("city_center") => Self::District(family),
            _ => Self::CityCenter,
        }
    }
}

#[derive(Clone, Copy)]
pub(in crate::game) struct PlacedDistrict {
    pub(in crate::game) name: Name,
    /// The district it is, or the one it stands in for.
    pub(in crate::game) family: Name,
    pub(in crate::game) pos: Pos,
    specialty: bool,
    pub(in crate::game) works: bool,
}

pub(in crate::game) struct PlacedDistricts(SmallList<PlacedDistrict, 16>);

impl PlacedDistricts {
    #[inline]
    pub(in crate::game) fn working(&self) -> impl Iterator<Item = &PlacedDistrict> {
        self.0.iter().filter(|placed| placed.works)
    }

    /// How many specialty districts work, as
    /// `REQUIREMENT_CITY_HAS_X_SPECIALTY_DISTRICTS` counts them.
    #[inline]
    pub(in crate::game) fn working_specialties(&self) -> usize {
        self.working().filter(|placed| placed.specialty).count()
    }

    /// Whether the city has what `seat` asks for, pillaged or not: only a building's own
    /// mark stops it.
    #[inline]
    pub(in crate::game) fn has(&self, seat: Seat) -> bool {
        match seat {
            Seat::CityCenter => true,
            Seat::District(family) => self.0.iter().any(|placed| placed.family == family),
        }
    }

    /// Whether a district of the kind works.
    #[inline]
    pub(in crate::game) fn seat_works(&self, seat: Seat) -> bool {
        match seat {
            Seat::CityCenter => true,
            Seat::District(family) => (self.0.iter()).any(|it| it.family == family && it.works),
        }
    }

    /// The first of its kind, which speaks for the city.
    #[inline]
    pub(in crate::game) fn first(&self, seat: Seat) -> Option<&PlacedDistrict> {
        let Seat::District(family) = seat else {
            return None;
        };
        self.0.iter().find(|placed| placed.family == family)
    }
}

impl Game {
    pub(in crate::game) fn placed_districts(&self, city: &City) -> PlacedDistricts {
        let mut list = SmallList::new(PlacedDistrict {
            name: crate::name!("city_center"),
            family: crate::name!("city_center"),
            pos: city.pos,
            specialty: false,
            works: false,
        });
        for (&name, &pos) in &city.districts {
            list.push(PlacedDistrict {
                name,
                family: self.rules.district_family_of(name),
                pos,
                specialty: self.rules.districts[name].specialty,
                works: self.district_is_active(city, name, pos),
            });
        }
        PlacedDistricts(list)
    }
}
