//! The way a detected Spy leaves the city: by its Aerodrome, Harbor, Commercial
//! Hub or City Center (`docs/FIDELITY.md`, "The way out is the player's to
//! choose").

use super::operation_odds::{self, Escape};
use super::{Game, Spy, SpyMission};
use crate::name::Name;

/// The shipped `Districts.TravelTime` of every way out of a city, slowest first:
/// the turns home, which game speed does not change.
const WAYS_OUT: [(&str, u32); 4] = [
    ("city_center", 4),
    ("commercial_hub", 3),
    ("harbor", 2),
    ("aerodrome", 1),
];

/// Player counter of a Spy that has yet to choose: 1, or 2 with a prize on it.
fn on_the_run(spy: u32) -> String {
    format!("spy_on_the_run:{spy}")
}

impl Game {
    /// Every way out of `city` with the turns home by it, slowest first. A district
    /// counts once it is finished, and not while it is pillaged.
    fn ways_out(&self, city: u32) -> Vec<(Name, u32)> {
        let Some(city) = self.cities.get(&city) else {
            return Vec::new();
        };
        let center = crate::name!("city_center");
        WAYS_OUT
            .into_iter()
            .map(|(family, turns)| (Name::new(family), turns))
            .filter(|(family, _)| {
                self.city_has_active_district_family(city, *family)
                    && !(*family == center && city.center_pillaged)
            })
            .collect()
    }

    /// Where the police wait: at one way out of the city, each as often as 5 less its
    /// `TravelTime` (`ae7d54` in the shipped library, "Police Exit Covered").
    pub(super) fn police_watch(&mut self, city: u32) -> Option<Name> {
        let ways = self.ways_out(city);
        let weight = |turns: u32| 5 - turns as usize;
        let all: usize = ways.iter().map(|(_, turns)| weight(*turns)).sum();
        if all == 0 {
            return None;
        }
        let mut at = self.rng.below(all);
        ways.into_iter().find_map(|(way, turns)| {
            let here = at < weight(turns);
            at = at.saturating_sub(weight(turns));
            here.then_some(way)
        })
    }

    /// The ways a computer player's Spy draws from: the game lists the city's districts
    /// with a `TravelTime` and does not ask whether they stand (`b04898`, "Spy
    /// EscapeRoute"). The police only wait in one that does.
    fn ways_a_computer_takes(&self, city: u32) -> Vec<Name> {
        let Some(city) = self.cities.get(&city) else {
            return Vec::new();
        };
        WAYS_OUT
            .into_iter()
            .map(|(family, _)| Name::new(family))
            .filter(|family| {
                *family == crate::name!("city_center")
                    || self.city_has_district_or_foundation_family(city, *family)
            })
            .collect()
    }

    /// `spy` has been seen at `mission` and must run. A person is asked which way. A
    /// computer player's Spy takes any way at random.
    pub(super) fn spy_must_run(&mut self, spy: &Spy, mission: &SpyMission, prize: bool) {
        let ways = if self.is_human_seat(spy.owner) {
            let ways = self.ways_out(mission.city);
            if ways.len() > 1 {
                self.players[spy.owner]
                    .counters
                    .insert(on_the_run(spy.id), 1 + i64::from(prize));
                return;
            }
            ways.into_iter().map(|(way, _)| way).collect()
        } else {
            self.ways_a_computer_takes(mission.city)
        };
        let way = match ways.len() {
            0 => crate::name!("city_center"),
            1 => ways[0],
            count => ways[self.rng.below(count)],
        };
        self.spy_runs(spy.id, way, prize);
    }

    /// The ways `spy` may choose between, with the turns home by each. Empty unless it
    /// has been detected this turn.
    pub(crate) fn ways_for_the_spy(&self, spy: &Spy) -> Vec<(Name, u32)> {
        match &spy.mission {
            Some(mission)
                if spy.captured_by.is_none()
                    && self.players[spy.owner]
                        .counters
                        .contains_key(&on_the_run(spy.id)) =>
            {
                self.ways_out(mission.city)
            }
            _ => Vec::new(),
        }
    }

    pub(in crate::game) fn do_spy_escape(
        &mut self,
        pid: usize,
        spy_id: u32,
        way: Name,
    ) -> Result<(), String> {
        let spy = self.spies.get(&spy_id).filter(|spy| spy.owner == pid);
        let Some(spy) = spy else {
            return Err("no such Spy".into());
        };
        if !self.ways_for_the_spy(spy).iter().any(|(by, _)| *by == way) {
            return Err("the Spy cannot leave that way".into());
        }
        let prize = self.players[pid].counters.remove(&on_the_run(spy_id)) == Some(2);
        self.spy_runs(spy_id, way, prize);
        Ok(())
    }

    /// `pid` ends its turn: a Spy that nobody told which way to run leaves on foot. The
    /// game does not let a turn end before the choice is made.
    pub(in crate::game) fn spies_on_the_run_leave_on_foot(&mut self, pid: usize) {
        let spies: Vec<u32> = self
            .spies
            .values()
            .filter(|spy| spy.owner == pid && !self.ways_for_the_spy(spy).is_empty())
            .map(|spy| spy.id)
            .collect();
        for spy in spies {
            let prize = self.players[pid].counters.remove(&on_the_run(spy)) == Some(2);
            self.spy_runs(spy, crate::name!("city_center"), prize);
        }
        // Whoever was called home in the meantime has nothing to choose any more.
        if self.is_human_seat(pid) {
            self.players[pid]
                .counters
                .retain(|key, _| !key.starts_with("spy_on_the_run:"));
        }
    }

    /// The run itself, by `way`.
    fn spy_runs(&mut self, spy_id: u32, way: Name, prize: bool) {
        let Some(spy) = self.spies.get(&spy_id).cloned() else {
            return;
        };
        let Some(mission) = spy.mission.clone() else {
            return;
        };
        let police = self.police_watch(mission.city) == Some(way);
        let roll = self.roll_three_dice();
        match operation_odds::escape(self.spy_escape_levels(&spy), police, roll) {
            Escape::Escaped => {
                if prize {
                    self.spy_mission_pays(spy_id, &mission, false);
                }
                let turns = WAYS_OUT
                    .iter()
                    .find(|(family, _)| way == *family)
                    .map_or(4, |(_, turns)| *turns);
                self.spy_return_home(spy_id, turns);
            }
            Escape::Captured => self.spy_is_caught(&spy, &mission, true, false),
            Escape::Killed => self.spy_is_caught(&spy, &mission, false, false),
        }
    }
}

#[cfg(test)]
mod tests;
