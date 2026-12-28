//! Great Generals and Great Admirals on the map of a simulated game.
//!
//! One appears when recruited (`0x5f8008`): of his player's cities with the
//! district of his class, in the one with the most Citizens. 660 of 674 people
//! of every class did in 90 logged games. A General stands in its City Center
//! and an Admiral at its Harbor. Without an Encampment a General comes to the
//! Capital, and without a Harbor an Admiral to the newest city on the coast.
//!
//! He is a unit from then on: he moves 4, shares a tile with a soldier but not
//! with a Builder, can be escorted, and goes home when an enemy steps on his
//! tile. He gives what `great_commanders.rs` says to the units beside him until
//! his player retires him, which is a deed done where he stands
//! ([`RetirePlace`], [`GreatPersonErrand`]). It takes Movement he has left: 1
//! of 1,263 logged people who could be used had none.
//!
//! `docs/FIDELITY.md`, "Generals and Admirals stand on the map".

use super::super::comandantes::Deed;
use super::super::*;
use crate::rules::{GreatPersonErrand, GreatPersonSpec, RetirePlace};

#[cfg(test)]
pub(in crate::game) mod tests;

impl Game {
    /// Whether a Great Person of `kind` becomes a unit when `pid` recruits one
    /// here. A live board's are the host's.
    pub(in crate::game) fn takes_the_field(&self, pid: usize, kind: &str) -> bool {
        matches!(kind, "general" | "admiral")
            && self.host_observed.is_empty()
            && self.players[pid].live_great_person_offers.is_none()
    }

    /// Where a new one appears, `None` for an Admiral without a coast. A player
    /// with no city yet has a General beside their first unit.
    pub(in crate::game) fn commander_station(&self, pid: usize, kind: &str) -> Option<Pos> {
        let sea = kind == "admiral";
        let district = if sea {
            crate::name!("harbor")
        } else {
            crate::name!("encampment")
        };
        let cities = self.player_city_ids(pid);
        let largest = cities
            .iter()
            .copied()
            .filter(|city| {
                self.city_district_family_position(&self.cities[city], district)
                    .is_some()
            })
            .max_by_key(|city| (self.cities[city].pop, Reverse(*city)));
        let city = largest.or_else(|| {
            if sea {
                cities
                    .iter()
                    .copied()
                    .rfind(|city| self.city_center_is_a_port(&self.cities[city]))
            } else {
                let capital = self.home_capital(pid).map(|city| city.id);
                capital.or_else(|| cities.first().copied())
            }
        });
        let afield = || {
            let first = self.player_unit_ids(pid).into_iter().next()?;
            Some(self.units[&first].pos)
        };
        match city {
            Some(city) => Some(self.cities[&city].pos),
            None if sea => None,
            None => afield(),
        }
    }

    /// Put the person just recruited on the map.
    pub(in crate::game) fn field_commander(
        &mut self,
        pid: usize,
        id: &str,
        person: &GreatPersonSpec,
    ) {
        let Some(at) = self.commander_station(pid, &person.kind) else {
            return;
        };
        let (kind, leads) = if person.kind == "admiral" {
            ("great_admiral", Leads::Sea(person.era))
        } else {
            ("great_general", Leads::Land(person.era))
        };
        let charges = person.charges as i32;
        self.put_a_commander_on_the_map(pid, kind, at, leads, Name::new(id), charges);
    }

    pub(in crate::game) fn put_a_commander_on_the_map(
        &mut self,
        pid: usize,
        kind: &str,
        at: Pos,
        leads: Leads,
        person: Name,
        charges: i32,
    ) {
        // In a port with its one water tile taken an Admiral had joined whoever stood there.
        let unit = self.place_new_unit(kind, pid, at).unwrap_or_else(|| {
            let room = self.nearest_start(Name::new(kind), pid, at);
            self.spawn_unit(kind, pid, room.unwrap_or(at))
        });
        let recruited = self.units.get_mut(&unit).unwrap();
        recruited.charges = charges;
        let pos = recruited.pos;
        Arc::make_mut(&mut self.great_commanders).push(GreatCommander {
            owner: pid,
            pos,
            leads,
            unit: Some(unit),
            person: Some(person),
        });
    }

    /// `unit` stands at `pos` now, or has left the map.
    pub(in crate::game) fn commander_stands_at(&mut self, unit: u32, pos: Option<Pos>) {
        let Some(place) = self
            .great_commanders
            .iter()
            .position(|commander| commander.unit == Some(unit))
        else {
            return;
        };
        let commanders = Arc::make_mut(&mut self.great_commanders);
        match pos {
            Some(pos) => commanders[place].pos = pos,
            None => {
                commanders.remove(place);
            }
        }
    }

    /// Who the Great General or Admiral `unit` is.
    pub(crate) fn commander_person(&self, unit: u32) -> Option<Name> {
        self.great_commanders
            .iter()
            .find(|commander| commander.unit == Some(unit))
            .and_then(|commander| commander.person)
    }

    pub(in crate::game) fn own_city_of_tile(&self, pid: usize, at: Pos) -> Option<u32> {
        let city = self.map.get(at)?.owner_city?;
        (self.cities.owner_of(city) == Some(pid)).then_some(city)
    }

    /// The soldier or ship on `at` that `person` can do his deed for.
    pub(in crate::game) fn soldier_with_commander(
        &self,
        pid: usize,
        person: &GreatPersonSpec,
        at: Pos,
    ) -> Option<u32> {
        let place = person.retires.as_deref()?;
        let sea = place.with.as_deref()? == "sea";
        self.unit_ids_at(at).iter().copied().find(|id| {
            let unit = &self.units[id];
            let spec = &self.rules.units[unit.kind];
            unit.owner == pid
                && spec.class == "military"
                && spec.domain.as_deref() != Some("air")
                && (spec.domain.as_deref() == Some("sea")) == sea
                && (!place.promotable || self.has_a_promotion_to_earn(*id))
                && (!place.single || (unit.formation == 0 && spec.can_formations))
        })
    }

    /// Whether `person` of `pid`'s may retire on `at`.
    fn retires_at(&self, pid: usize, person: &GreatPersonSpec, at: Pos) -> bool {
        let place = person.retires.as_deref().cloned().unwrap_or_default();
        let RetirePlace {
            with,
            alone,
            district,
            ..
        } = place;
        // Only those of the General's or the Admiral's own domain are in the way: a
        // soldier who has embarked is none to an Admiral.
        let soldiers = || {
            let by_sea = person.kind == "admiral";
            self.unit_ids_at(at).iter().any(|unit| {
                let spec = &self.rules.units[self.units[unit].kind];
                spec.class == "military"
                    && spec.domain.as_deref() != Some("air")
                    && (spec.domain.as_deref() == Some("sea")) == by_sea
            })
        };
        if with.is_some() && self.soldier_with_commander(pid, person, at).is_none()
            || alone && soldiers()
        {
            return false;
        }
        if let Some(district) = district {
            let stands_on_it = self.own_city_of_tile(pid, at).is_some_and(|city| {
                let city = &self.cities[&city];
                // A city keeps no entry for its center.
                if district == "city_center" {
                    city.pos == at
                } else {
                    self.city_district_family_position(city, district) == Some(at)
                }
            });
            if !stands_on_it {
                return false;
            }
        }
        let effect = |key: &str| person.effects.get(key).copied().unwrap_or(0.0) as usize;
        if effect("plot_luxury") > 0 && self.luxury_seen_on(pid, at).is_none() {
            return false;
        }
        // Sun Tzu writes his book where Great Works of Writing are made, in his
        // player's own land.
        let (relics, books) = (effect("relics"), effect("great_work_writing"));
        if relics > 0 && !self.can_house_great_works(pid, "relic", relics)
            || books > 0
                && (self.own_city_of_tile(pid, at).is_none()
                    || !self.can_house_great_works(pid, "writing", books))
        {
            return false;
        }
        let errand = person.gifts.as_deref().and_then(|gifts| gifts.errand);
        match errand {
            Some(GreatPersonErrand::AdjacentBarbarians) => self.barb_pid.is_some_and(|enemy| {
                self.wdisk(at, 1).into_iter().any(|near| {
                    self.unit_ids_at(near)
                        .iter()
                        .any(|unit| self.units[unit].owner == enemy)
                })
            }),
            Some(GreatPersonErrand::EnemyDistricts) => {
                // A tile can name a city this board does not hold. A seat's
                // view keeps a city it remembers with its center alone
                // (`public_city`), so razing it there clears that one tile and
                // leaves the name on the rest. No districts are known there.
                let city = self.map.get(at).and_then(|tile| tile.owner_city);
                city.and_then(|city| self.cities.get(&city))
                    .is_some_and(|city| {
                        self.is_at_war(pid, city.owner) && !self.open_districts(city).is_empty()
                    })
            }
            Some(GreatPersonErrand::BecomeSuzerain) => {
                self.territory_owner_at(at).is_some_and(|owner| {
                    self.players[owner].is_city_state()
                        && self.has_met_city_state(pid, owner)
                        && !self.is_at_war(pid, owner)
                        && self.suzerain_of(owner) != Some(pid)
                })
            }
            _ => true,
        }
    }

    /// Whether `pid` may retire the Great General or Admiral `uid` where he is.
    pub(crate) fn can_retire_commander(&self, pid: usize, uid: u32) -> bool {
        self.units.get(&uid).is_some_and(|unit| {
            unit.owner == pid
                && unit.moves_left > 0.0
                && (if unit.kind == "great_diplomat" {
                    self.diplomatic_marriage_target(pid, unit.pos).is_some()
                } else {
                    self.commander_person(uid)
                        .is_some_and(|id| match Deed::of(id) {
                            Some(deed) => self.comandante_retires_at(pid, deed, unit.pos),
                            None => self.retires_at(pid, &self.rules.great_people[id], unit.pos),
                        })
                })
        })
    }

    /// Every tile `pid` knows of where `uid` could retire. For a deed that can be
    /// done anywhere, those of `pid`'s own land and army.
    pub(crate) fn commander_places(&self, pid: usize, uid: u32) -> Vec<Pos> {
        if self
            .units
            .get(&uid)
            .is_some_and(|u| u.owner == pid && u.kind == "great_diplomat")
        {
            return self.diplomatic_marriage_places(pid);
        }
        let Some(id) = self.commander_person(uid) else {
            return Vec::new();
        };
        let known = &self.players[pid].explored;
        let soldiers = self.units.with_owner_ids(pid, |units| {
            units
                .iter()
                .map(|unit| &self.units[unit])
                .filter(|unit| self.rules.units[unit.kind].class == "military")
                .map(|unit| unit.pos)
                .collect::<BTreeSet<Pos>>()
        });
        let own = self
            .player_city_ids(pid)
            .into_iter()
            .flat_map(|city| {
                let city = &self.cities[&city];
                city.owned_tiles
                    .iter()
                    .copied()
                    .chain([city.pos])
                    .collect::<Vec<Pos>>()
            })
            .collect::<BTreeSet<Pos>>();
        let mut places: BTreeSet<Pos> = own.union(&soldiers).copied().collect();
        let water = |place: Pos| {
            let tile = self.map.get(place);
            tile.is_some_and(|tile| self.rules.is_water(tile))
        };
        if let Some(deed) = Deed::of(id) {
            places.retain(|&at| !water(at) && self.comandante_retires_at(pid, deed, at));
            return places.into_iter().collect();
        }
        let person = &self.rules.great_people[id];
        let errand = person.gifts.as_deref().and_then(|gifts| gifts.errand);
        match errand {
            Some(GreatPersonErrand::AdjacentBarbarians) => {
                let camps: Vec<Pos> = self
                    .units
                    .values()
                    .filter(|unit| Some(unit.owner) == self.barb_pid && known.contains(&unit.pos))
                    .map(|unit| unit.pos)
                    .collect();
                places.extend(camps.into_iter().flat_map(|camp| self.wdisk(camp, 1)));
            }
            Some(GreatPersonErrand::EnemyDistricts | GreatPersonErrand::BecomeSuzerain) => {
                let minors = errand == Some(GreatPersonErrand::BecomeSuzerain);
                places.extend(
                    self.cities
                        .values()
                        .filter(|city| self.players[city.owner].is_city_state() == minors)
                        .flat_map(|city| city.owned_tiles.iter().copied())
                        .filter(|tile| known.contains(tile)),
                );
            }
            _ if person.effects.contains_key("plot_luxury") => {
                places.extend(
                    self.map
                        .tiles
                        .values()
                        .filter(|tile| tile.resource.is_some() && known.contains(&tile.pos))
                        .map(|tile| tile.pos),
                );
            }
            _ => {}
        }
        let sea = person.kind == "admiral";
        places.retain(|&place| {
            (water(place) == sea || sea && self.city_at(place).is_some())
                && self.retires_at(pid, person, place)
        });
        places.into_iter().collect()
    }

    /// The one of `places` where his deed is worth the most: the strongest
    /// soldier, the city that needs him, a luxury `pid` lacks.
    pub(crate) fn best_commander_place(&self, pid: usize, uid: u32, places: &[Pos]) -> Option<Pos> {
        let id = self.commander_person(uid)?;
        if let Some(deed) = Deed::of(id) {
            return self.best_comandante_place(pid, deed, places);
        }
        let person = &self.rules.great_people[id];
        let has = |effect: &str| person.effects.contains_key(effect);
        let sea = person.kind == "admiral";
        let soldier = if has("land_unit_promotion_level") || has("naval_unit_promotion_level") {
            self.great_person_promotion_unit(pid, sea)
        } else if has("land_unit_formation") || has("naval_unit_formation") {
            self.great_person_formation_unit(pid, if sea { "sea" } else { "land" })
        } else {
            None
        };
        if let Some(soldier) = soldier {
            let at = self.units[&soldier].pos;
            return places.contains(&at).then_some(at);
        }
        if has("plot_luxury") {
            let wanted = self.luxury_to_send_home(pid)?;
            let has_it = |place: &&Pos| self.luxury_seen_on(pid, **place) == Some(wanted);
            return places.iter().find(has_it).copied();
        }
        let gifts = person.gifts.as_deref()?;
        if gifts.errand == Some(GreatPersonErrand::BecomeSuzerain) {
            // Where a rival has sent the most.
            let envoys = |place: &Pos| {
                let minor = self.territory_owner_at(*place)?;
                Some(self.most_envoys_of_a_rival(pid, minor))
            };
            return places.iter().copied().rev().max_by_key(envoys);
        }
        if gifts.keeps == Default::default() {
            return None;
        }
        let city = self.city_for_keepsakes(pid, gifts, None)?;
        let theirs = |place: &&Pos| self.own_city_of_tile(pid, **place) == Some(city);
        places.iter().find(theirs).copied()
    }

    /// Retire the Great General or Admiral `uid`: his deed, where he stands.
    pub(in crate::game) fn do_retire_great_person(
        &mut self,
        pid: usize,
        uid: u32,
    ) -> Result<(), String> {
        let unit = self.own_unit(pid, uid)?;
        if unit.kind == "great_diplomat" {
            return self.diplomatic_marriage(pid, uid);
        }
        let id = self
            .commander_person(uid)
            .ok_or_else(|| "only a Great General or a Great Admiral retires".to_string())?;
        if unit.moves_left <= 0.0 {
            return Err("a Great Person with no movement left cannot retire".into());
        }
        let at = unit.pos;
        if let Some(deed) = Deed::of(id) {
            if !self.comandante_retires_at(pid, deed, at) {
                return Err(format!("{} cannot retire here", deed.name()));
            }
            self.comandante_acts(pid, deed, at);
            self.note(pid, "People", format!("retired {}", deed.name()), Some(at));
            self.remove_unit(uid);
            self.grow_the_lavra_he_retired_in(pid, at);
            return Ok(());
        }
        let person = self.rules.great_people[id].clone();
        if !self.retires_at(pid, &person, at) || !self.act_on_errand(pid, &person, Some(at)) {
            return Err(format!("{} cannot retire here", person.name));
        }
        self.great_person_acts(pid, &person, Some(at));
        self.vatican_great_person_pressure(pid, Some(at));
        self.note(pid, "People", format!("retired {}", person.name), Some(at));
        if unit.charges > 1 {
            let unit = self.units.get_mut(&uid).unwrap();
            unit.charges -= 1;
            unit.moves_left = 0.0;
            unit.acted = true;
            return Ok(());
        }
        self.remove_unit(uid);
        self.grow_the_lavra_he_retired_in(pid, at);
        Ok(())
    }

    fn grow_the_lavra_he_retired_in(&mut self, pid: usize, at: Pos) {
        let city = self.own_city_of_tile(pid, at).filter(|city| {
            self.city_district_effect(&self.cities[city], "border_growth_on_great_person") > 0.0
        });
        if let Some(city) = city {
            self.expand_borders(city);
        }
    }
}
