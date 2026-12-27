//! What a Free City fights and builds with.
//!
//! The Free Cities learn little, and they inherit nothing. Each of their cities keeps a
//! record from the day it broke away: the best units its owner could train there, the
//! walls it could build, and the Urban Defenses it stood behind. Two melee units rise at
//! once, and one more unit every fifth turn. They are the city's own, and are gone when it
//! joins anybody (`5600b8`, `560794` and `5605e4` in the installed library). What the city
//! trains with its own Production comes on top, from what the Free Cities have learned.
//! See docs/FIDELITY.md, "A Free City raises its own army".

use super::*;

/// A Free City's record.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Rebels {
    /// Its owner had Urban Defenses, and it keeps them.
    pub urban_defenses: bool,
    pub melee: Option<Name>,
    pub ranged: Option<Name>,
    pub light_cavalry: Option<Name>,
    pub builder: Option<Name>,
    pub walls: BTreeSet<Name>,
    /// Turns since the last of its units rose.
    pub turns: u32,
    /// The units that rose, the fallen among them.
    pub units: BTreeSet<u32>,
}

/// A unit rises on every fifth turn,
const TURNS_TO_RISE: u32 = 5;
/// unless this many stand already, Builders aside.
const MOST_UNITS: usize = 6;
/// How far from the city they rise, and how far off a ruin calls for a Builder.
const REACH: i32 = 3;
/// No Builder rises with an enemy this near.
const DANGER: i32 = 5;

impl Game {
    /// The record of a city about to break away from its owner.
    pub(in crate::game) fn rebels_of(&self, cid: u32) -> Rebels {
        let city = &self.cities[&cid];
        let owner = city.owner;
        let mut rebels = Rebels {
            urban_defenses: self.has_urban_defenses(city),
            walls: (self.rules.buildings.iter())
                .filter(|(_, wall)| wall.is_wall() && self.unlocked(owner, &wall.tech, &wall.civic))
                .map(|(name, _)| *name)
                .collect(),
            ..Rebels::default()
        };
        let strength = |unit: Name| self.rules.units[unit].strength;
        for unit in self.units_a_city_could_train(owner, cid) {
            let best = match self.rules.units[unit].promotion_class.as_str() {
                "melee" => &mut rebels.melee,
                "light_cavalry" => &mut rebels.light_cavalry,
                "ranged" => &mut rebels.ranged,
                // `CLASS_RANGED` has the Ranger too.
                _ if unit == crate::name!("ranger") => &mut rebels.ranged,
                _ if unit == crate::name!("builder") => &mut rebels.builder,
                _ => continue,
            };
            if best.is_none_or(|best| strength(unit) > strength(best)) {
                *best = Some(unit);
            }
        }
        rebels
    }

    /// Up to `count` of the city's best melee units rise beside it.
    pub(super) fn raise_defenders(&mut self, cid: u32, count: usize) {
        let melee = self.cities[&cid].rebels.as_ref().and_then(|r| r.melee);
        for _ in 0..count {
            self.raise_rebel(cid, melee);
        }
    }

    /// Put `unit` on the nearest free land by the city: not in it, nor in a district.
    fn raise_rebel(&mut self, cid: u32, unit: Option<Name>) {
        let Some(unit) = unit else {
            return;
        };
        let (owner, center) = (self.cities[&cid].owner, self.cities[&cid].pos);
        let mut plots = self.wdisk(center, REACH);
        plots.sort_by_key_shared(|pos| (self.wdist(center, *pos), *pos));
        let free = plots.into_iter().find(|&pos| {
            pos != center
                && self.map.get(pos).is_some_and(|tile| {
                    self.rules.is_passable(tile)
                        && !self.rules.is_water(tile)
                        && tile.district.is_none()
                })
                && self.unit_ids_at(pos).is_empty()
        });
        if let Some(pos) = free {
            let uid = self.spawn_unit(unit.as_str(), owner, pos);
            let city = self.cities.get_mut(&cid).unwrap();
            if let Some(rebels) = &mut city.rebels {
                rebels.units.insert(uid);
            }
        }
    }

    /// The Free Cities' own turn: every city of theirs counts toward its next unit, and
    /// one with nothing to do repairs its districts, then its buildings, then builds the
    /// walls its last owner could have.
    pub(in crate::game) fn rebels_rise(&mut self, pid: usize) {
        if !self.players[pid].is_free_city {
            return;
        }
        for cid in self.player_city_ids(pid) {
            if self.cities[&cid].rebels.is_none() {
                continue;
            }
            self.muster_rebels(pid, cid);
            if self.cities[&cid].queue.is_empty() {
                if let Some(work) = self.work_for_rebels(pid, cid) {
                    let _ = self.do_produce(pid, cid, &work);
                }
            }
        }
    }

    fn muster_rebels(&mut self, pid: usize, cid: u32) {
        let units = &self.units;
        let city = self.cities.get_mut(&cid).unwrap();
        let Some(rebels) = &mut city.rebels else {
            return;
        };
        rebels.turns += 1;
        if rebels.turns < TURNS_TO_RISE {
            return;
        }
        rebels
            .units
            .retain(|uid| units.get(uid).is_some_and(|unit| unit.owner == pid));
        let builders = (rebels.units.iter())
            .filter(|uid| units[uid].charges > 0)
            .count();
        if rebels.units.len() - builders >= MOST_UNITS {
            return;
        }
        rebels.turns = 0;
        let (builder, center) = (rebels.builder, city.pos);
        let soldiers = [rebels.melee, rebels.ranged, rebels.light_cavalry];
        let wants_a_builder = builders == 0
            && self.lies_in_ruins_near(center)
            && !self.enemy_soldier_near(pid, center);
        let unit = if wants_a_builder {
            builder
        } else {
            soldiers[self.rng.below(soldiers.len())]
        };
        self.raise_rebel(cid, unit);
    }

    fn lies_in_ruins_near(&self, center: Pos) -> bool {
        self.wdisk(center, REACH).into_iter().any(|pos| {
            self.map
                .get(pos)
                .is_some_and(|tile| tile.pillaged && tile.improvement.is_some())
        })
    }

    fn enemy_soldier_near(&self, pid: usize, center: Pos) -> bool {
        self.units.values().any(|unit| {
            self.wdist(center, unit.pos) <= DANGER
                && self.rules.units[unit.kind].class == "military"
                && self.is_at_war(pid, unit.owner)
        })
    }

    fn work_for_rebels(&self, pid: usize, cid: u32) -> Option<Item> {
        let repairs = self.producible_repairs(pid, cid);
        let of_a_district = |item: &&Item| matches!(item, Item::Repair { repair, .. } if *repair == crate::name!("district"));
        if let Some(repair) = repairs.iter().find(of_a_district).or(repairs.first()) {
            return Some(repair.clone());
        }
        let known = &self.cities[&cid].rebels.as_ref()?.walls;
        self.next_wall(pid, cid)
            .filter(|wall| matches!(wall, Item::Building { building } if known.contains(building)))
    }

    /// Its own units go when a Free City joins anybody, wherever they stand.
    pub(in crate::game) fn disband_rebels(&mut self, free_cities: usize, rebels: &Rebels) {
        for &uid in &rebels.units {
            if (self.units.get(&uid)).is_some_and(|unit| unit.owner == free_cities) {
                self.remove_unit(uid);
            }
        }
    }
}

#[cfg(test)]
mod tests;
