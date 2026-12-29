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
    /// It has sent a raid already. It strikes back at the first who hurts it, and once.
    #[serde(default)]
    pub struck_back: bool,
    #[serde(default)]
    pub raid: Option<Raid>,
}

/// Soldiers of the Free Cities on their way to a city of whoever hurt one of theirs
/// (`Free Cities Raid` in `Operations.xml`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Raid {
    pub target: u32,
    /// Empty until enough soldiers are free to go.
    pub party: BTreeSet<u32>,
}

/// A unit rises on every fifth turn,
const TURNS_TO_RISE: u32 = 5;
/// unless this many stand already, Builders aside.
const MOST_UNITS: usize = 6;
/// How far from the city they rise, and how far off a ruin calls for a Builder.
const REACH: i32 = 3;
/// No Builder rises with a dangerous enemy this near.
const DANGER: i32 = 5;
/// `Free Cities Assault Force`: two to six soldiers,
const PARTY: std::ops::RangeInclusive<usize> = 2..=6;
/// who may be this much weaker than what awaits them.
const MAY_BE_WEAKER_BY: f64 = 40.0;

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
        self.send_raids(pid);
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
        let away = self.raiders(pid);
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
        // Whoever is away on a raid is not counted either.
        let soldiers_here = (rebels.units.iter())
            .filter(|uid| units[uid].charges <= 0 && !away.contains(uid))
            .count();
        if soldiers_here >= MOST_UNITS {
            return;
        }
        rebels.turns = 0;
        let (builder, center) = (rebels.builder, city.pos);
        let soldiers = [rebels.melee, rebels.ranged, rebels.light_cavalry];
        let wants_a_builder = builders == 0
            && self.lies_in_ruins_near(center)
            && !self.dangerous_enemy_near(pid, center);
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

    /// An enemy within [`DANGER`] that threatens some city of theirs: a gun with the city in
    /// range, or anybody else less than two turns' walk from it (`4f6190` in the Windows
    /// library, "Prioritize Units Near My Cities").
    fn dangerous_enemy_near(&self, pid: usize, center: Pos) -> bool {
        let homes: Vec<Pos> = (self.player_city_ids(pid).iter())
            .map(|cid| self.cities[cid].pos)
            .collect();
        self.units.values().any(|unit| {
            let spec = &self.rules.units[unit.kind];
            self.wdist(center, unit.pos) <= DANGER
                && spec.class == "military"
                && self.is_at_war(pid, unit.owner)
                && homes.iter().any(|&home| {
                    let distance = self.wdist(home, unit.pos);
                    if spec.ranged_strength > 0.0 {
                        distance <= spec.range
                    } else {
                        f64::from(distance) < 2.0 * spec.moves
                    }
                })
        })
    }

    /// Somebody attacked a Free City or its Encampment, or pillaged on its land. The first
    /// time, the Free Cities send soldiers to the first city of whoever did it (`19aa00`,
    /// `19a420`, `19a640` and `19a190` in the Windows library).
    pub(in crate::game) fn a_free_city_was_hurt(&mut self, cid: u32, by: usize) {
        let Some(city) = self.cities.get(&cid) else {
            return;
        };
        if by == city.owner || !self.players[city.owner].is_free_city {
            return;
        }
        let Some(&target) = self.player_city_ids(by).first() else {
            return;
        };
        let city = self.cities.get_mut(&cid).unwrap();
        if let Some(rebels) = city.rebels.as_mut().filter(|rebels| !rebels.struck_back) {
            rebels.struck_back = true;
            rebels.raid = Some(Raid {
                target,
                party: BTreeSet::new(),
            });
        }
    }

    /// The soldiers of the Free Cities that are away on a raid.
    fn raiders(&self, pid: usize) -> BTreeSet<u32> {
        let raids = (self.cities.values())
            .filter(|city| city.owner == pid)
            .filter_map(|city| city.rebels.as_ref()?.raid.as_ref());
        raids.flat_map(|raid| raid.party.iter().copied()).collect()
    }

    /// Raids whose party is not together yet look for soldiers, and one that is lost, or
    /// has nothing left to take, is over.
    fn send_raids(&mut self, pid: usize) {
        for cid in self.player_city_ids(pid) {
            let raid = |city: &City| city.rebels.as_ref()?.raid.clone();
            let Some(mut raid) = raid(&self.cities[&cid]) else {
                continue;
            };
            let set_out = !raid.party.is_empty();
            raid.party
                .retain(|uid| self.units.get(uid).is_some_and(|unit| unit.owner == pid));
            let taken = (self.cities.get(&raid.target)).is_none_or(|city| city.owner == pid);
            let over = taken || (set_out && raid.party.is_empty());
            if !over && !set_out {
                raid.party = self.party_for(pid, cid, raid.target);
            }
            if let Some(rebels) = &mut self.cities.get_mut(&cid).unwrap().rebels {
                rebels.raid = (!over).then_some(raid);
            }
        }
    }

    /// The soldiers nearest to `cid` who are free to go: as many as the smallest party, and
    /// more until they are a match for the city they go to and the soldiers around it.
    fn party_for(&self, pid: usize, cid: u32, target: u32) -> BTreeSet<u32> {
        let away = self.raiders(pid);
        let strength = |uid: &u32| {
            let spec = &self.rules.units[self.units[uid].kind];
            spec.strength.max(spec.ranged_strength)
        };
        let fights = |unit: &Unit| self.rules.units[unit.kind].class == "military";
        let (rally, goal) = (self.cities[&cid].pos, &self.cities[&target]);
        let mut free: Vec<u32> = (self.units.values())
            .filter(|unit| unit.owner == pid && fights(unit) && !away.contains(&unit.id))
            .map(|unit| unit.id)
            .collect();
        if free.len() < *PARTY.start() {
            return BTreeSet::new();
        }
        free.sort_by_key_shared(|uid| (self.wdist(rally, self.units[uid].pos), *uid));
        let guards = (self.units.values())
            .filter(|unit| unit.owner == goal.owner && fights(unit))
            .filter(|unit| self.wdist(goal.pos, unit.pos) <= REACH)
            .map(|unit| strength(&unit.id));
        let enough = self.city_strength(target) + guards.sum::<f64>() - MAY_BE_WEAKER_BY;
        let mut party = BTreeSet::new();
        let mut together = 0.0;
        for uid in free.into_iter().take(*PARTY.end()) {
            if party.len() >= *PARTY.start() && together >= enough {
                break;
            }
            together += strength(&uid);
            party.insert(uid);
        }
        party
    }

    /// Where a unit of the Free Cities belongs: the city it was sent to on a raid, or the
    /// one it rose in, or the nearest of theirs.
    pub(crate) fn home_of_a_rebel(&self, uid: u32) -> Option<Pos> {
        let unit = self.units.get(&uid)?;
        let mut born = None;
        let mut nearest = None;
        for city in self.cities.values().filter(|city| city.owner == unit.owner) {
            if let Some(rebels) = &city.rebels {
                let raid = rebels.raid.as_ref();
                if let Some(raid) = raid.filter(|raid| raid.party.contains(&uid)) {
                    if let Some(target) = self.cities.get(&raid.target) {
                        return Some(target.pos);
                    }
                }
                if rebels.units.contains(&uid) {
                    born = Some(city.pos);
                }
            }
            let here = (self.wdist(unit.pos, city.pos), city.id, city.pos);
            if nearest.is_none_or(|nearest| here < nearest) {
                nearest = Some(here);
            }
        }
        born.or(nearest.map(|(_, _, pos)| pos))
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
