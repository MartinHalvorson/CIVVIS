//! Siphon Funds, as the installed library keeps its accounts.
//!
//! The Spy brings home the city's whole Gold and one more, for each turn the mission
//! takes. That sum is looked at again in every turn before the last and only grows
//! (`be2af4`): the best turn counts, and a mission of a single turn, which has none
//! before its last, brings nothing.
//!
//! The victim's treasury is not touched. The city owes the sum instead (`be2f24`,
//! `ae7fa8`), and its whole Gold a turn stays away from its owner until that is paid
//! (`a52bb8`). In 310 logged thefts from our own cities the treasury fell short by the
//! city's Gold in each of the next turns, until the haul was made up
//! (`docs/FIDELITY.md`, "Siphon Funds").

use super::*;

/// What Spies have on a city's Gold.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Siphoned {
    /// Gold already in a thief's hands that the city has yet to make up.
    #[serde(default)]
    pub owed: i64,
    /// What each Spy at work here has together so far, by its id.
    #[serde(default)]
    pub hauls: BTreeMap<u32, i64>,
}

impl Siphoned {
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }
}

impl Game {
    /// What `mission` is worth by the city's Gold of this moment.
    fn siphon_estimate(&self, mission: &SpyMission) -> i64 {
        let turns = i64::from(mission.ends.saturating_sub(mission.started));
        turns * (self.city_yields(mission.city).gold.floor() as i64 + 1)
    }

    /// A turn passes over a Spy that is still siphoning.
    pub(in crate::game) fn siphon_goes_on(&mut self, spy: u32) {
        let mission = self.spies.get(&spy).and_then(|spy| spy.mission.clone());
        let Some(mission) = mission.filter(|mission| mission.kind == "siphon_funds") else {
            return;
        };
        if !self.cities.contains_key(&mission.city) {
            return;
        }
        let worth = self.siphon_estimate(&mission);
        let city = self.cities.get_mut(&mission.city).unwrap();
        let haul = city.siphoned.hauls.entry(spy).or_insert(0);
        // A single coin more does not count.
        if worth - *haul >= 2 {
            *haul = worth;
        }
    }

    /// The Gold `spy` has together at the end of `mission`. A mission that was under way
    /// before this board was taken over from a live game goes by the city's Gold of now.
    pub(super) fn siphoned_haul(&self, spy: u32, mission: &SpyMission) -> i64 {
        if mission.ends.saturating_sub(mission.started) <= 1 {
            return 0;
        }
        let hauls = &self.cities[&mission.city].siphoned.hauls;
        (hauls.get(&spy).copied())
            .unwrap_or_else(|| self.siphon_estimate(mission))
            .max(0)
    }

    /// The Spy's owner has the Gold, and the city is to make it up.
    pub(super) fn siphon_pays(&mut self, thief: usize, city: u32, haul: i64) {
        self.players[thief].gold += haul as f64;
        self.cities.get_mut(&city).unwrap().siphoned.owed += haul;
    }

    /// The part of `made`, a city's Gold of this turn, that goes to make up what Spies
    /// took from it.
    pub(in crate::game) fn gold_kept_from_its_owner(&mut self, city: u32, made: f64) -> f64 {
        if self.cities[&city].siphoned.owed <= 0 {
            return 0.0;
        }
        let siphoned = &mut self.cities.get_mut(&city).unwrap().siphoned;
        let kept = siphoned.owed.min(made.floor().max(0.0) as i64);
        siphoned.owed -= kept;
        kept as f64
    }
}

#[cfg(test)]
mod tests;
