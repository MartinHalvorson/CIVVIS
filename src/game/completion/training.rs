//! Where a city trains its units, what keeps it from buying one, and where a new unit
//! first stands (docs/FIDELITY.md, "Where a new unit starts").
use super::*;

impl Game {
    /// The places where `city` can train a `kind`, in the order it uses them: a ship in the
    /// Harbor and a soldier in the Encampment, each before the City Center, and everyone
    /// else in the Center alone. A Center in ruins trains nobody, and a contaminated one
    /// only Builders. Aircraft have bases of their own ([`Game::has_room_at_the_aerodrome`]).
    pub(in crate::game) fn training_places(&self, city: &City, kind: Name) -> [Option<Pos>; 2] {
        let spec = &self.rules.units[kind];
        let ship = spec.domain.as_deref() == Some("sea");
        let family = if ship {
            Some(crate::name!("harbor"))
        } else if spec.class == "military"
            || (city.center_pillaged && kind == crate::name!("military_engineer"))
        {
            Some(crate::name!("encampment"))
        } else {
            None
        };
        let district = family
            .and_then(|family| self.city_active_district_family_position(city, family))
            .filter(|pos| !self.fallout_at(*pos) && !self.enemy_holds(city.owner, *pos));
        let center = if self.fallout_at(city.pos) {
            kind == crate::name!("builder")
        } else {
            !city.center_pillaged && (!ship || self.city_center_is_a_port(city))
        };
        [district, center.then_some(city.pos)]
    }

    /// Whether `city` has a place to train a `kind`.
    pub(in crate::game) fn has_training_place(&self, city: &City, kind: Name) -> bool {
        if self.rules.units[kind].domain.as_deref() == Some("air") {
            return self.has_room_at_the_aerodrome(city);
        }
        self.training_places(city, kind).iter().any(Option::is_some)
    }

    /// Whether another aircraft fits the city's own Aerodrome. The slot of its City
    /// Center does not count. A live game's own menu has asked this already.
    fn has_room_at_the_aerodrome(&self, city: &City) -> bool {
        self.host_buildable.contains_key(&city.id)
            || self
                .city_active_district_family_position(city, crate::name!("aerodrome"))
                .is_some_and(|pos| self.can_air_base_at(city.owner, pos, None))
    }

    /// Whether `city` trains and buys ships: its City Center touches water, a lake's
    /// included, or it has a working Harbor however far inland the Center is.
    pub(in crate::game) fn city_launches_ships(&self, city: &City) -> bool {
        (!city.center_pillaged && self.city_center_is_a_port(city))
            || self.has_training_place(city, crate::name!("galley"))
    }

    /// Whether a bought `kind` has somewhere to stand: a place that trains it and holds no
    /// unit it may not share a tile with ("Too many units of the same class in this
    /// location."). What the city is working on takes no room, and neither do religious
    /// units, which only a City Center in ruins stops. Aircraft ask for a slot.
    pub(in crate::game) fn purchase_slot_open(&self, city: &City, kind: Name) -> bool {
        let spec = &self.rules.units[kind];
        if spec.domain.as_deref() == Some("air") {
            return self.has_room_at_the_aerodrome(city);
        }
        self.training_places(city, kind)
            .into_iter()
            .flatten()
            .any(|pos| spec.class == "religious" || self.may_start_at(kind, city.owner, pos))
    }

    /// Whether a new `kind` of `owner`'s may first stand on `pos`: ground it can stand on, or
    /// for a ship one of its own City Centers on the water, with nobody in its way.
    pub(in crate::game) fn may_start_at(&self, kind: Name, owner: usize, pos: Pos) -> bool {
        let Some(tile) = self.map.get(pos) else {
            return false;
        };
        let city = self.city_at(pos).map(|cid| &self.cities[&cid]);
        if !self.rules.is_passable(tile) || city.is_some_and(|city| city.owner != owner) {
            return false;
        }
        let spec = &self.rules.units[kind];
        let great_person = spec.class == "civilian"
            && kind != crate::name!("trader")
            && self.great_person_plots.get(&pos) == Some(&owner);
        if great_person {
            return false;
        }
        // A foreign Trader is travelling its route and holds no tile.
        let trader = crate::name!("trader");
        let ship = spec.domain.as_deref() == Some("sea");
        let port = ship && city.is_some_and(|city| self.city_center_is_a_port(city));
        (port || self.rules.is_water(tile) == ship)
            && self.unit_ids_at(pos).iter().all(|other| {
                let other = &self.units[other];
                other.kind == trader
                    || (other.owner == owner && !self.shares_stacking_layer(kind, other.kind))
            })
    }

    /// The first of `places` that has room for a new `kind`, or else a tile beside them. (The
    /// real game stacks it in the first place all the same, and its owner has to step one of
    /// the two aside.)
    fn open_place_near(&self, kind: Name, owner: usize, places: &[Pos]) -> Option<Pos> {
        let beside = places.iter().flat_map(|place| self.nbrs(*place));
        places
            .iter()
            .copied()
            .chain(beside)
            .find(|pos| self.may_start_at(kind, owner, *pos))
    }

    /// The tile nearest to `from` that has room for a new `kind`.
    pub(in crate::game) fn nearest_start(
        &self,
        kind: Name,
        owner: usize,
        from: Pos,
    ) -> Option<Pos> {
        let open = |pos: &Pos| self.may_start_at(kind, owner, *pos);
        let tiles = self.map.tiles.keys().copied().filter(open);
        tiles.min_by_key(|pos| (self.wdist(from, *pos), *pos))
    }

    /// Put a new `kind` in the first of `places` that has room, or else beside them.
    pub(in crate::game) fn start_near(
        &mut self,
        kind: Name,
        owner: usize,
        places: &[Pos],
    ) -> Option<u32> {
        let start = self.open_place_near(kind, owner, places)?;
        Some(self.spawn_unit(kind.as_str(), owner, start))
    }

    /// Where a `kind` that `city` trains or sells first stands, if there is room for it.
    pub(in crate::game) fn city_unit_start(&self, city: &City, kind: Name) -> Option<Pos> {
        if self.rules.units[kind].domain.as_deref() == Some("air") {
            return self.new_aircraft_base(city.owner, city.pos);
        }
        let mut places: Vec<Pos> = self
            .training_places(city, kind)
            .into_iter()
            .flatten()
            .collect();
        if places.is_empty() {
            places.push(city.pos);
        }
        self.open_place_near(kind, city.owner, &places)
    }

    /// Put a unit that `cid` trained or sold where that city starts its kind.
    pub(in crate::game) fn place_city_unit(&mut self, cid: u32, kind: Name) -> Option<u32> {
        let city = &self.cities[&cid];
        let (owner, start) = (city.owner, self.city_unit_start(city, kind)?);
        let unit = self.spawn_unit(kind.as_str(), owner, start);
        if kind == crate::name!("archaeologist") {
            self.units.get_mut(&unit)?.home_museum = Some(cid);
        }
        Some(unit)
    }
}
