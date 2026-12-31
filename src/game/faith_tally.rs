//! How many cities follow each faith, counted once until a city changes.
//!
//! A score, the alarm over a rival near a Religious Victory and the test for a
//! converted civilization each went through every city and worked out its
//! faith, for every player that asked. Late in a game that was ten million
//! readings in 240 turns.

use super::{City, Game};
use crate::idmap::IdMap;
use std::sync::Arc;

/// The cities that follow each faith. The roster keeps it with the cities it
/// describes: see `Cities::faiths`.
#[derive(Default)]
pub(crate) struct FaithTally {
    faiths: Vec<Faith>,
    /// By owner, one of the cities that follow what more than half of the
    /// owner's cities do.
    majorities: Vec<Option<u32>>,
}

struct Faith {
    name: String,
    /// By owner, how many cities follow it, and one of them.
    followers: Vec<(usize, u32)>,
}

impl FaithTally {
    fn of(cities: &IdMap<City>, faith_of: impl for<'c> Fn(&'c City) -> Option<&'c str>) -> Self {
        let owners = cities
            .values()
            .map(|city| city.owner + 1)
            .max()
            .unwrap_or(0);
        let mut held = vec![0; owners];
        let mut faiths: Vec<Faith> = Vec::new();
        for city in cities.values() {
            held[city.owner] += 1;
            let Some(name) = faith_of(city) else {
                continue;
            };
            let known = faiths.iter().position(|faith| faith.name == name);
            let faith = known.unwrap_or_else(|| {
                faiths.push(Faith {
                    name: name.to_owned(),
                    followers: vec![(0, 0); owners],
                });
                faiths.len() - 1
            });
            let (count, one) = &mut faiths[faith].followers[city.owner];
            *count += 1;
            *one = city.id;
        }
        let majority = |owner: usize| {
            let mut followers = faiths.iter().map(|faith| faith.followers[owner]);
            followers.find_map(|(count, one)| (count * 2 > held[owner]).then_some(one))
        };
        let majorities = (0..owners).map(majority).collect();
        FaithTally { faiths, majorities }
    }

    fn followers(&self, faith: &str) -> &[(usize, u32)] {
        let known = self.faiths.iter().find(|known| known.name == faith);
        known.map_or(&[], |known| &known.followers)
    }
}

impl Game {
    fn faiths(&self) -> Arc<FaithTally> {
        self.cities
            .faiths(|cities| FaithTally::of(cities, |city| self.city_religion(city)))
    }

    /// How many cities on the board follow `faith`.
    pub(crate) fn cities_that_follow(&self, faith: &str) -> usize {
        let faiths = self.faiths();
        faiths.followers(faith).iter().map(|(count, _)| count).sum()
    }

    /// How many of `owner`'s cities on the board follow `faith`.
    pub(crate) fn cities_of_that_follow(&self, owner: usize, faith: &str) -> usize {
        let faiths = self.faiths();
        faiths
            .followers(faith)
            .get(owner)
            .map_or(0, |(count, _)| *count)
    }

    /// The faith that more than half of `owner`'s cities on the board follow.
    pub(super) fn faith_of_most_cities(&self, owner: usize) -> Option<&str> {
        let one_of_them = (*self.faiths().majorities.get(owner)?)?;
        self.city_religion(&self.cities[&one_of_them])
    }
}

#[cfg(test)]
mod tests;
