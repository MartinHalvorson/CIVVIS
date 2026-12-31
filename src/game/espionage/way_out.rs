//! The way a detected Spy leaves the city: by its Aerodrome, Harbor, Commercial
//! Hub or City Center (`docs/FIDELITY.md`, "The way out is the player's to
//! choose").

use super::operation_odds::{self, Escape};
use super::{Action, Game, Spy, SpyMission};
use crate::name::Name;

/// The shipped `Districts.TravelTime` of every way out of a city, slowest first: the
/// turns home, which game speed does not change. Then the rows of `Districts` that a plain
/// district of the kind answers to: its own, and that of each district which replaces it
/// (`6c3df8`), here the Suguba, and the Royal Navy Dockyard and the Cothon.
const WAYS_OUT: [(&str, u32, usize); 4] = [
    ("city_center", 4, 1),
    ("commercial_hub", 3, 2),
    ("harbor", 2, 3),
    ("aerodrome", 1, 1),
];

/// Player counter of a Spy that has yet to choose: 1, or 2 with a prize on it.
fn on_the_run(spy: u32) -> String {
    format!("spy_on_the_run:{spy}")
}

impl Game {
    /// Every way out of `city`, slowest first: `(district, turns home, rows)`. A district
    /// counts once it is finished, pillaged or not (`HasDistrict`, `2e0b8c`), and with
    /// `begun` as soon as its ground is broken.
    fn ways_out(&self, city: u32, begun: bool) -> Vec<(Name, u32, usize)> {
        let Some(city) = self.cities.get(&city) else {
            return Vec::new();
        };
        let center = crate::name!("city_center");
        WAYS_OUT
            .into_iter()
            .map(|(family, turns, rows)| {
                // One that replaces another answers to its own row and to that one's.
                let family = Name::new(family);
                let plain = family == center || city.districts.contains_key(family);
                (family, turns, if plain { rows } else { rows.min(2) })
            })
            .filter(|(family, ..)| {
                *family == center
                    || self.city_has_district_family(city, *family)
                    || begun && self.city_has_district_or_foundation_family(city, *family)
            })
            .collect()
    }

    /// Where the police wait (`ae7d54` in the shipped library, "Police Exit Covered"). They
    /// go through the rows of `Districts` and pick one that the city has, each as often as
    /// 5 less its `TravelTime`. Nobody can leave by the row of a district that the city's
    /// own only stands for, and there they wait in vain: `None`.
    pub(in crate::game) fn police_watch(&mut self, city: u32) -> Option<Name> {
        let ways = self.ways_out(city, false);
        let weight = |turns: u32| 5 - turns as usize;
        let all = (ways.iter())
            .map(|(_, turns, rows)| weight(*turns) * rows)
            .sum::<usize>()
            .max(1);
        let mut at = self.rng.below(all);
        for (way, turns, rows) in ways {
            if at < weight(turns) * rows {
                return (at < weight(turns)).then_some(way);
            }
            at -= weight(turns) * rows;
        }
        None
    }

    /// `spy` has been seen at `mission` and must run. A person is asked which way. A
    /// computer player's Spy takes any at random, and a district still being built is one
    /// to it (`b04898`, "Spy EscapeRoute"), where the police never wait.
    pub(super) fn spy_must_run(&mut self, spy: &Spy, mission: &SpyMission, prize: bool) {
        let person = self.is_human_seat(spy.owner);
        let ways = self.ways_out(mission.city, !person);
        if person && ways.len() > 1 {
            self.players[spy.owner]
                .counters
                .insert(on_the_run(spy.id), 1 + i64::from(prize));
            return;
        }
        let at = self.rng.below(ways.len().max(1));
        if let Some((way, ..)) = ways.get(at) {
            self.spy_runs(spy.id, *way, prize);
        }
    }

    /// The ways `spy` may choose between. Empty unless it has been detected this turn.
    pub(super) fn ways_for_the_spy(&self, spy: &Spy) -> Vec<Name> {
        match &spy.mission {
            Some(mission)
                if spy.captured_by.is_none()
                    && self.players[spy.owner]
                        .counters
                        .contains_key(&on_the_run(spy.id)) =>
            {
                (self.ways_out(mission.city, false).into_iter())
                    .map(|(way, ..)| way)
                    .collect()
            }
            _ => Vec::new(),
        }
    }

    /// The orders that answer for `spy`. A seat's own board does not show the districts of
    /// a rival city and has them from the game's ([`Game::spy_menus_abroad`]).
    pub(super) fn escapes_on_offer(&self, spy: &Spy) -> Vec<Action> {
        if let Some((_, menu)) = self.spy_menus.get(&spy.id) {
            return (menu.iter())
                .filter(|action| matches!(action, Action::SpyEscape { .. }))
                .cloned()
                .collect();
        }
        (self.ways_for_the_spy(spy).into_iter())
            .map(|by| Action::SpyEscape { spy: spy.id, by })
            .collect()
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
        let run = Action::SpyEscape {
            spy: spy_id,
            by: way,
        };
        if !self.escapes_on_offer(spy).contains(&run) {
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
        let counters = &mut self.players[pid].counters;
        let left: Vec<String> = (counters.keys())
            .filter(|key| key.starts_with("spy_on_the_run:"))
            .map(str::to_string)
            .collect();
        for key in left {
            counters.remove(&key);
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
                    .find(|(family, ..)| way == *family)
                    .map_or(4, |(_, turns, _)| *turns);
                self.spy_return_home(spy_id, turns);
            }
            Escape::Captured => self.spy_is_caught(&spy, &mission, true, false),
            Escape::Killed => self.spy_is_caught(&spy, &mission, false, false),
        }
    }
}

#[cfg(test)]
mod tests;
