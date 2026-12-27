//! What becomes of aircraft whose base is pillaged or walked onto, and of a Fort or an
//! Airstrip outside all borders (docs/FIDELITY.md, "Aircraft that lose their base").
use super::*;

#[cfg(test)]
mod tests;

impl Game {
    /// Where `uid` goes when it must leave its base: the first with room in the order the
    /// game keeps them, not the nearest (`aed14c`). City Centers and Aerodromes come first
    /// in the order they were laid out, then Aircraft Carriers, then Airstrips.
    fn first_base_for(&self, uid: u32) -> Option<Pos> {
        let (owner, from) = (self.units[&uid].owner, self.units[&uid].pos);
        let range = self.air_rebase_range(uid);
        let fits = |base: &Pos| {
            *base != from
                && self.wdist(from, *base) <= range
                && self.can_air_base_at(owner, *base, Some(uid))
        };
        let ids = self.player_city_ids(owner);
        let mut cities: Vec<&City> = ids.iter().map(|cid| &self.cities[cid]).collect();
        cities.sort_by_key_shared(|city| city.roster_place);
        let centers = cities.iter().map(|city| city.pos);
        let fields = cities.iter().flat_map(|city| {
            let places = city.districts.iter();
            places.filter_map(|(district, pos)| {
                self.district_is_family(district, crate::name!("aerodrome"))
                    .then_some(*pos)
            })
        });
        if let Some(base) = centers.chain(fields).find(fits) {
            return Some(base);
        }
        let carried = |base: &Pos| {
            self.unit_ids_at(*base)
                .iter()
                .any(|id| self.units[id].kind == "aircraft_carrier")
        };
        let mut others: Vec<Pos> = self.map.tiles.keys().copied().filter(fits).collect();
        others.sort_by_key_shared(|base| (!carried(base), self.wdist(from, *base), *base));
        others.first().copied()
    }

    /// A pillaged base loses every aircraft slot at once. Aircraft beyond the capacity left
    /// fly to [`Self::first_base_for`]; with none in reach they are destroyed.
    pub(super) fn scatter_aircraft_from(&mut self, pos: Pos) {
        let mut aircraft = self.unit_ids_at(pos).to_vec();
        aircraft.retain(|unit| self.is_aircraft(*unit));
        aircraft.sort_unstable();
        let retained = aircraft
            .first()
            .map(|unit| self.air_capacity_at(self.units[unit].owner, pos).max(0) as usize)
            .unwrap_or(0);
        for uid in aircraft.into_iter().skip(retained) {
            if !self.units.contains_key(&uid) {
                continue;
            }
            if let Some(base) = self.first_base_for(uid) {
                self.relocate(uid, base);
                let unit = self.units.get_mut(&uid).unwrap();
                unit.moves_left = 0.0;
                unit.attacks_left = 0;
                unit.acted = true;
                unit.air_patrol = false;
                unit.air_patrol_pos = None;
            } else {
                self.lose_aircraft(uid);
            }
        }
    }

    fn is_aircraft(&self, uid: u32) -> bool {
        self.rules.units[self.units[&uid].kind].domain.as_deref() == Some("air")
    }

    fn lose_aircraft(&mut self, uid: u32) {
        let owner = self.units[&uid].owner;
        self.remove_unit(uid);
        self.on_unit_lost(owner);
    }

    /// As `pid`'s turn begins, their aircraft under an enemy who can fight are gone, and
    /// what they built outside all borders belongs to the enemy who stands on it.
    pub(super) fn lose_what_an_enemy_stands_on(&mut self, pid: usize) {
        if !self.players[pid].is_major() || self.war_mask_cached(pid) == Some(0) {
            return;
        }
        let mut overrun = self.player_unit_ids(pid);
        overrun.retain(|uid| self.is_aircraft(*uid) && self.enemy_holds(pid, self.units[uid].pos));
        for uid in overrun {
            self.lose_aircraft(uid);
        }
        let outside = |unit: &Unit| {
            self.map.get(unit.pos).is_some_and(|tile| {
                tile.owner_city.is_none()
                    && tile.improvement_owner == Some(pid)
                    && tile.improvement.is_some_and(|built| {
                        self.rules.improvements[built].can_build_outside_territory
                    })
            })
        };
        let taken: Vec<(Pos, usize)> = (self.units.values())
            .filter(|unit| unit.owner != pid && outside(unit))
            .filter(|unit| self.can_fight(unit) && self.is_at_war(pid, unit.owner))
            .map(|unit| (unit.pos, unit.owner))
            .collect();
        for (pos, holder) in taken {
            self.map.tiles.get_mut(&pos).unwrap().improvement_owner = Some(holder);
        }
    }
}
