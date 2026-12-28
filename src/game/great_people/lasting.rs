//! What a Great Person gives every building of a kind, and what ends the giving.
//!
//! Hypatia, Newton, Einstein, Leonardo and Watt act in a district, and what they give
//! stays with it. It reaches the cities their people have then and each one they found
//! later, until that district is pillaged. The cities that have it keep it; those founded
//! afterwards never get it, not even once the district is repaired (`docs/FIDELITY.md`,
//! "A city taken later gets nothing from Newton").

use super::*;
use crate::rules::{GreatPersonBuildingYields, GreatPersonSpec};

/// Where one of them acted, and what they give.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LastingGift {
    pub at: Pos,
    pub gives: GreatPersonBuildingYields,
    /// The district has been pillaged since.
    pub ended: bool,
}

/// What these people together give the buildings of an empire.
pub(super) fn given_to_buildings(people: &[&GreatPersonSpec]) -> GreatPersonBuildingYields {
    let given = |effect: &str| -> i16 {
        let amounts = people.iter().filter_map(|one| one.effects.get(effect));
        amounts.sum::<f64>().round() as i16
    };
    GreatPersonBuildingYields {
        library_science: given("libraries_science"),
        university_science: given("universities_science"),
        research_lab_science: given("research_labs_science"),
        workshop_culture: given("workshops_culture"),
        factory_production: given("factories_production"),
    }
}

impl Game {
    /// `person` has acted. If they give to buildings, keep the district they did it in.
    pub(super) fn keep_the_place_of(&mut self, pid: usize, person: &GreatPersonSpec) {
        let gives = given_to_buildings(&[person]);
        if gives.is_none() {
            return;
        }
        let family = if gives.workshop_culture != 0 || gives.factory_production != 0 {
            crate::name!("industrial_zone")
        } else {
            crate::name!("campus")
        };
        // The city whose district gets the buildings some of them bring as well.
        let chosen = (person.gifts.as_deref())
            .and_then(|gifts| self.city_for_keepsakes(pid, gifts, None))
            .and_then(|city| {
                self.city_active_district_family_position(&self.cities[&city], family)
            });
        let at = chosen.or_else(|| {
            let seats = self.player_city_ids(pid).into_iter().filter_map(|city| {
                let city = &self.cities[&city];
                let at = self.city_active_district_family_position(city, family)?;
                Some(((city.pop, Reverse(city.id)), at))
            });
            seats.max_by_key(|(largest, _)| *largest).map(|(_, at)| at)
        });
        if let Some(at) = at {
            self.players[pid].lasting_gifts.push(LastingGift {
                at,
                gives,
                ended: false,
            });
        }
    }

    /// Asked as each turn of `pid` begins: a district is not repaired before that.
    pub(in crate::game) fn end_the_gifts_of_pillaged_districts(&mut self, pid: usize) {
        for gift in &mut self.players[pid].lasting_gifts {
            let place = self.map.get(gift.at);
            gift.ended |= place.is_some_and(|tile| tile.district.is_some() && tile.pillaged);
        }
    }

    /// What a city `pid` founds now comes too late for.
    pub(in crate::game) fn gifts_that_have_ended(&self, pid: usize) -> GreatPersonBuildingYields {
        let mut ended = GreatPersonBuildingYields::default();
        for gift in self.players[pid]
            .lasting_gifts
            .iter()
            .filter(|gift| gift.ended)
        {
            ended.library_science += gift.gives.library_science;
            ended.university_science += gift.gives.university_science;
            ended.research_lab_science += gift.gives.research_lab_science;
            ended.workshop_culture += gift.gives.workshop_culture;
            ended.factory_production += gift.gives.factory_production;
        }
        ended
    }
}
