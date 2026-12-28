//! Great People who act in a place their owner may not have yet: beside
//! Barbarians, on an enemy's land, in a city-state, at an Aerodrome.
//!
//! In Civilization VI they are recruited like anybody else and stay on the map
//! until somebody sends them there. Here a person has no unit, so recruiting
//! one whose place is missing leaves them waiting, and the owner's next turn
//! asks again. Refusing the recruitment instead, as the other conditions do,
//! would leave the whole class standing behind them: nobody would have a
//! Classical General while Boudica saw no Barbarian.

use super::*;
use crate::rules::{GreatPersonErrand, GreatPersonGifts, GreatPersonSpec};

mod plaza;

#[cfg(test)]
mod tests;

const WAITING: &str = "great_person_waiting:";
const WAITING_END: &str = "great_person_waiting;";

impl Game {
    /// Use one charge of a person just recruited, or have them wait.
    pub(super) fn use_great_person(&mut self, pid: usize, id: &str, spec: &GreatPersonSpec) {
        if !self.act_on_errand(pid, spec, None) {
            *self.players[pid]
                .counters
                .entry(format!("{WAITING}{id}"))
                .or_insert(0) += 1;
            return;
        }
        self.named_great_person_effect(pid, spec);
        self.vatican_great_person_pressure(pid, None);
    }

    /// Everyone still waiting whose place is there by now acts.
    pub(super) fn send_waiting_great_people(&mut self, pid: usize) {
        self.place_waiting_diplomats(pid);
        let mut waiting: Vec<(String, i64)> = Vec::new();
        self.players[pid]
            .counters
            .for_each_rule_in_range(WAITING, WAITING_END, |key, charges| {
                waiting.push((key[WAITING.len()..].to_string(), charges));
            });
        for (id, charges) in waiting {
            let Some(spec) = self.rules.great_people.get(id.as_str()).cloned() else {
                continue;
            };
            self.players[pid].counters.remove(&format!("{WAITING}{id}"));
            for _ in 0..charges {
                self.use_great_person(pid, &id, &spec);
            }
        }
    }

    /// `false` when this person needs a place that is not there, or is not the
    /// one a General or Admiral stands `at`.
    pub(in crate::game) fn act_on_errand(
        &mut self,
        pid: usize,
        spec: &GreatPersonSpec,
        at: Option<Pos>,
    ) -> bool {
        let Some(gifts) = spec.gifts.as_deref() else {
            return true;
        };
        match gifts.errand {
            None => true,
            Some(GreatPersonErrand::OwnDistrict) => self
                .city_for_keepsakes(pid, gifts, at)
                .map(|city| self.leave_keepsakes(city, gifts))
                .is_some(),
            Some(GreatPersonErrand::AdjacentBarbarians) => self.turn_adjacent_barbarians(pid, at),
            Some(GreatPersonErrand::EnemyDistricts) => self.raise_enemy_districts(pid, gifts, at),
            Some(GreatPersonErrand::BecomeSuzerain) => self.take_a_city_state_over(pid, at),
            Some(GreatPersonErrand::AbsorbCityState) => self.absorb_a_city_state(pid, gifts),
        }
    }

    /// Where the person is, or could be if they have no unit of their own: with
    /// any of the owner's land troops.
    fn troop_positions(&self, pid: usize, at: Option<Pos>) -> BTreeSet<Pos> {
        if let Some(at) = at {
            return BTreeSet::from([at]);
        }
        self.units.with_owner_ids(pid, |units| {
            units
                .iter()
                .map(|unit| &self.units[unit])
                .filter(|unit| {
                    let spec = &self.rules.units[unit.kind];
                    spec.class == "military"
                        && !matches!(spec.domain.as_deref(), Some("sea" | "air"))
                        && !self.is_embarked(unit)
                })
                .map(|unit| unit.pos)
                .collect()
        })
    }

    /// Boudica: every Barbarian unit within one tile of her changes sides. She
    /// goes where most of them are.
    fn turn_adjacent_barbarians(&mut self, pid: usize, at: Option<Pos>) -> bool {
        let Some(barbarian) = self.barb_pid.filter(|barbarian| *barbarian != pid) else {
            return false;
        };
        let turned = self
            .troop_positions(pid, at)
            .into_iter()
            .map(|at| {
                self.wdisk(at, 1)
                    .into_iter()
                    .flat_map(|near| self.units_at(near))
                    .filter(|unit| self.units[unit].owner == barbarian)
                    .collect::<Vec<u32>>()
            })
            .rev()
            .max_by_key(Vec::len)
            .unwrap_or_default();
        for &unit in &turned {
            self.transfer_unit_owner(unit, pid);
        }
        !turned.is_empty()
    }

    /// Tupac Amaru: a unit on each district of an enemy city that has no
    /// defenses and nobody standing on it. He enters with the army, so it is a
    /// city on whose land some of the owner's troops stand.
    fn raise_enemy_districts(
        &mut self,
        pid: usize,
        gifts: &GreatPersonGifts,
        at: Option<Pos>,
    ) -> bool {
        let Some(unit) = gifts.unit else {
            return false;
        };
        let entered: BTreeSet<u32> = self
            .troop_positions(pid, at)
            .into_iter()
            .filter_map(|at| self.map.get(at)?.owner_city)
            // A view can keep a razed city's name on a tile: see `retires_at`.
            .filter(|city| {
                let owner = self.cities.get(city).map(|city| city.owner);
                owner.is_some_and(|owner| self.is_at_war(pid, owner))
            })
            .collect();
        let open = entered
            .into_iter()
            .map(|city| self.open_districts(&self.cities[&city]))
            .rev()
            .max_by_key(Vec::len)
            .unwrap_or_default();
        let unit = self.player_unit_replacement(pid, unit);
        for &at in &open {
            self.spawn_unit(&unit, pid, at);
        }
        !open.is_empty()
    }

    pub(in crate::game) fn open_districts(&self, city: &City) -> Vec<Pos> {
        city.districts
            .iter()
            .filter(|(district, _)| {
                !self.district_is_family(**district, crate::name!("city_center"))
                    && !self.district_has_defenses(**district)
            })
            .map(|(_, at)| *at)
            .filter(|at| {
                self.unit_ids_at(*at).is_empty()
                    && self.map.get(*at).is_some_and(|tile| {
                        self.rules.is_passable(tile) && !self.rules.is_water(tile)
                    })
            })
            .collect()
    }

    pub(in crate::game) fn most_envoys_of_a_rival(&self, pid: usize, minor: usize) -> i64 {
        self.players
            .iter()
            .filter(|player| player.is_major() && player.id != pid)
            .map(|player| self.envoys_at(player.id, minor))
            .max()
            .unwrap_or(0)
    }

    /// Matthew Perry: enough Envoys to be Suzerain, and everybody else's gone.
    /// He goes where a rival has sent the most, so that it costs them most.
    fn take_a_city_state_over(&mut self, pid: usize, at: Option<Pos>) -> bool {
        let target = (0..self.players.len())
            .filter(|&minor| at.is_none_or(|at| self.territory_owner_at(at) == Some(minor)))
            .filter(|&minor| {
                self.players[minor].is_city_state()
                    && self.has_met_city_state(pid, minor)
                    && !self.is_at_war(pid, minor)
                    && self.suzerain_of(minor) != Some(pid)
            })
            .map(|minor| (self.most_envoys_of_a_rival(pid, minor), Reverse(minor)))
            .max();
        let Some((best, Reverse(minor))) = target else {
            return false;
        };
        let missing = (best + 1).max(3) - self.envoys_at(pid, minor);
        for other in (0..self.players.len()).filter(|&other| other != pid) {
            self.set_envoys(other, minor, 0);
        }
        if missing > 0 {
            self.set_envoys(pid, minor, self.raw_envoys_at(pid, minor) + missing);
        }
        true
    }

    /// Stamford Raffles: the largest city-state whose Suzerain the owner is
    /// becomes their own city, and keeps his Loyalty.
    fn absorb_a_city_state(&mut self, pid: usize, gifts: &GreatPersonGifts) -> bool {
        let target = self
            .suzerained_minors(pid)
            .into_iter()
            .filter(|&minor| !self.is_at_war(pid, minor))
            .flat_map(|minor| self.player_city_ids(minor))
            .max_by_key(|city| (self.cities[city].pop, Reverse(*city)));
        let Some(city) = target else {
            return false;
        };
        self.receive_city_state(pid, city, gifts);
        true
    }

    fn receive_city_state(&mut self, pid: usize, city: u32, gifts: &GreatPersonGifts) {
        self.transfer_city(city, pid, false);
        let joined = self.cities.get_mut(&city).unwrap();
        joined.loyalty = 100.0;
        joined.free_city_pressure.clear();
        self.leave_keepsakes(city, gifts);
    }
}
